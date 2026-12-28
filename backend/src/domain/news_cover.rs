//! A capa de uma notícia: a imagem do portal, de fora e sem confiança, vira duas
//! miniaturas em JPEG escritas pelo Prumo. Os bytes que chegam nunca são os que
//! saem: só os pixels passam, sem os metadados, os perfis e os comentários do
//! arquivo original. O porquê de cada limite está em `docs/agenda.md` ("Capas").
//!
//! **Recusa antes de alocar.** O pod tem 192 MiB. O cabeçalho diz o tamanho da
//! imagem, e a conta do que a decodificação vai ocupar ([`MAX_WORKING_BYTES`]) sai
//! dele, antes do primeiro pixel. O decodificador de JPEG não respeita o limite de
//! memória da crate `image`, por isso a conta dele é daqui ([`JpegFrame`]): o
//! progressivo guarda todos os coeficientes da imagem antes do primeiro pixel.

use std::io::Cursor;

use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageResult, Limits, Rgb, RgbImage};

/// A maior largura da capa.
pub const COVER_WIDTH: u32 = 640;
/// A largura da miniatura pequena, a do cartão com a capa ao lado do título.
pub const THUMB_WIDTH: u32 = 240;
/// O maior arquivo aceito de um portal, compactado.
pub const MAX_SOURCE_BYTES: usize = 4 * 1024 * 1024;
/// O que a decodificação pode ocupar, além do arquivo.
pub const MAX_WORKING_BYTES: u64 = 32 * 1024 * 1024;
/// O maior lado aceito.
const MAX_SIDE: u32 = 8_000;
/// Menor que isto é logotipo ou pixel de contagem, não capa.
const MIN_WIDTH: u32 = 200;
const MIN_HEIGHT: u32 = 100;
/// Quantas vezes um lado pode ser o outro: faixa e tira não são capa.
const MAX_ASPECT: u32 = 3;
const JPEG_QUALITY: u8 = 75;
/// O WebP decodifica num quadro próprio e copia para o de saída: até 4 bytes por
/// ponto em cada um.
const WEBP_BYTES_PER_PIXEL: u64 = 8;

/// As duas medidas da mesma capa, já em JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub jpeg: Vec<u8>,
    pub thumb: Vec<u8>,
}

/// Por que a imagem não virou capa. Nenhum destes se resolve tentando de novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CoverError {
    #[error("formato de imagem nao aceito")]
    Format,
    #[error("imagem grande demais")]
    TooLarge,
    #[error("imagem pequena ou estreita demais")]
    TooSmall,
    #[error("imagem ilegivel")]
    Unreadable,
}

fn unreadable(_: image::ImageError) -> CoverError {
    CoverError::Unreadable
}

/// O que o cabeçalho de um JPEG diz sobre o custo de abri-lo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct JpegFrame {
    width: u32,
    height: u32,
    channels: u64,
    /// As amostras dos três planos, já com a cor em meia resolução.
    samples: u64,
    /// Progressivo, ou com os planos em passadas separadas: os coeficientes da
    /// imagem inteira (2 bytes cada) ficam na memória até o fim.
    buffered: bool,
}

/// Um componente do quadro: as amostras por bloco em cada direção.
fn sampling(&[_, factors, _]: &[u8; 3]) -> Option<(u64, u64)> {
    let factors = u64::from(factors);
    let (h, v) = (factors >> 4, factors & 0x0f);
    ((1..=4).contains(&h) && (1..=4).contains(&v)).then_some((h, v))
}

impl JpegFrame {
    /// O segmento `SOFn`: precisão, altura, largura e os componentes.
    fn of_segment(marker: u8, body: &[u8]) -> Option<Self> {
        let height = u32::from(u16::from_be_bytes([*body.get(1)?, *body.get(2)?]));
        let width = u32::from(u16::from_be_bytes([*body.get(3)?, *body.get(4)?]));
        let count = usize::from(*body.get(5)?);
        let components: Option<Vec<(u64, u64)>> = body
            .get(6..)?
            .as_chunks::<3>()
            .0
            .iter()
            .take(count)
            .map(sampling)
            .collect();
        let components = components.filter(|c| c.len() == count && count > 0)?;
        let widest = components.iter().map(|c| c.0).max()?;
        let tallest = components.iter().map(|c| c.1).max()?;
        let units = u64::from(width).div_ceil(8 * widest) * u64::from(height).div_ceil(8 * tallest);
        Some(Self {
            width,
            height,
            channels: if count == 1 { 1 } else { 3 },
            samples: units * components.iter().map(|(h, v)| h * v * 64).sum::<u64>(),
            // SOF2, 6, 10 e 14 são os progressivos.
            buffered: matches!(marker, 0xc2 | 0xc6 | 0xca | 0xce),
        })
    }

    /// Lê os segmentos até o começo dos dados. A miniatura que alguns arquivos
    /// levam dentro do EXIF fica dentro de um segmento, e é pulada com ele.
    fn read(bytes: &[u8]) -> Option<Self> {
        let mut at = 2;
        let mut frame: Option<(Self, usize)> = None;
        loop {
            if *bytes.get(at)? != 0xff {
                return None;
            }
            let marker = *bytes.get(at + 1)?;
            if marker == 0xff {
                at += 1;
                continue;
            }
            let length = usize::from(u16::from_be_bytes([
                *bytes.get(at + 2)?,
                *bytes.get(at + 3)?,
            ]));
            let body = bytes.get(at + 4..at + 2 + length)?;
            match marker {
                0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                    frame = Some((Self::of_segment(marker, body)?, usize::from(*body.get(5)?)));
                }
                0xda => {
                    let (mut frame, components) = frame?;
                    frame.buffered |= usize::from(*body.first()?) < components;
                    return Some(frame);
                }
                _ => {}
            }
            at += 2 + length;
        }
    }

    fn working_bytes(self) -> u64 {
        let output = u64::from(self.width) * u64::from(self.height) * self.channels;
        output + if self.buffered { self.samples * 2 } else { 0 }
    }
}

/// O tamanho serve de capa e a decodificação cabe na memória?
fn admit((width, height): (u32, u32), working_bytes: u64) -> Result<(), CoverError> {
    if width > MAX_SIDE || height > MAX_SIDE || working_bytes > MAX_WORKING_BYTES {
        return Err(CoverError::TooLarge);
    }
    let strip = width > height * MAX_ASPECT || height > width * MAX_ASPECT;
    if width < MIN_WIDTH || height < MIN_HEIGHT || strip {
        return Err(CoverError::TooSmall);
    }
    Ok(())
}

/// Os pixels, e como girá-los (a câmera grava deitado e anota o giro).
fn decode<D: ImageDecoder>(mut decoder: D) -> ImageResult<(DynamicImage, Orientation)> {
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(MAX_WORKING_BYTES);
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation()?;
    Ok((DynamicImage::from_decoder(decoder)?, orientation))
}

fn read_pixels(bytes: Vec<u8>) -> Result<(DynamicImage, Orientation), CoverError> {
    match image::guess_format(&bytes).map_err(|_| CoverError::Format)? {
        ImageFormat::Jpeg => {
            let frame = JpegFrame::read(&bytes).ok_or(CoverError::Unreadable)?;
            admit((frame.width, frame.height), frame.working_bytes())?;
            let decoder = JpegDecoder::new(Cursor::new(bytes)).map_err(unreadable)?;
            decode(decoder).map_err(unreadable)
        }
        ImageFormat::Png => {
            let mut limits = Limits::no_limits();
            limits.max_alloc = Some(MAX_WORKING_BYTES);
            let decoder =
                PngDecoder::with_limits(Cursor::new(bytes), limits).map_err(unreadable)?;
            admit(decoder.dimensions(), decoder.total_bytes())?;
            decode(decoder).map_err(unreadable)
        }
        ImageFormat::WebP => {
            let decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(unreadable)?;
            let (width, height) = decoder.dimensions();
            let working = u64::from(width) * u64::from(height) * WEBP_BYTES_PER_PIXEL;
            admit((width, height), working)?;
            decode(decoder).map_err(unreadable)
        }
        _ => Err(CoverError::Format),
    }
}

/// A altura que mantém a proporção na largura pedida.
fn height_for(width: u32, (from_width, from_height): (u32, u32)) -> u32 {
    let exact = f64::from(from_height) * f64::from(width) / f64::from(from_width.max(1));
    (exact.round() as u32).max(1)
}

/// Reduz para `width`, sem nunca ampliar. A imagem muito maior passa antes por uma
/// média de blocos até o dobro da medida: a redução fina trabalha em ponto
/// flutuante e, na imagem inteira, custaria mais memória que a decodificação. A
/// inteira é solta antes dela.
fn reduced(mut image: DynamicImage, width: u32) -> DynamicImage {
    let size = |image: &DynamicImage| (image.width(), image.height());
    let coarse = width * 2;
    if image.width() > coarse {
        image = image.thumbnail_exact(coarse, height_for(coarse, size(&image)));
    }
    if image.width() <= width {
        return image;
    }
    image.resize_exact(width, height_for(width, size(&image)), FilterType::Triangle)
}

/// Sem transparência: o fundo do desenho recortado vira branco.
fn flattened(image: &DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let source = image.to_rgba8();
    RgbImage::from_fn(source.width(), source.height(), |x, y| {
        let [r, g, b, alpha] = source.get_pixel(x, y).0;
        let over_white = |channel: u8| {
            let mixed = u16::from(channel) * u16::from(alpha) + 255 * (255 - u16::from(alpha));
            // A média de dois bytes pesada por um byte cabe num byte.
            (mixed / 255) as u8
        };
        Rgb([over_white(r), over_white(g), over_white(b)])
    })
}

fn encoded(image: &RgbImage) -> Result<Vec<u8>, CoverError> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(image)
        .map_err(unreadable)?;
    Ok(out)
}

/// As duas medidas da capa, na mesma decodificação. Trabalho de processador: quem
/// chama roda fora das tarefas assíncronas, uma imagem por vez.
pub fn cover_of(bytes: Vec<u8>) -> Result<Cover, CoverError> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(CoverError::TooLarge);
    }
    let (pixels, orientation) = read_pixels(bytes)?;
    // Deitada, a largura da capa ainda é a altura do arquivo.
    let turned = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let width = if turned {
        height_for(COVER_WIDTH, (pixels.height(), pixels.width()))
    } else {
        COVER_WIDTH
    };
    let mut small = DynamicImage::ImageRgb8(flattened(&reduced(pixels, width)));
    small.apply_orientation(orientation);
    let small = small.into_rgb8();
    let jpeg = encoded(&small)?;
    let (width, height) = small.dimensions();
    let thumb = encoded(&reduced(DynamicImage::ImageRgb8(small), THUMB_WIDTH).into_rgb8())?;
    Ok(Cover {
        width,
        height,
        jpeg,
        thumb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage};

    /// Metade de cima vermelha, a de baixo azul.
    fn picture(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |_, y| {
            if y < height / 2 {
                Rgb([200, 20, 20])
            } else {
                Rgb([20, 20, 200])
            }
        })
    }

    fn bytes_of(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn read(jpeg: &[u8]) -> RgbImage {
        image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg)
            .unwrap()
            .into_rgb8()
    }

    fn reddish(pixel: &Rgb<u8>) -> bool {
        pixel.0[0] > 150 && pixel.0[2] < 90
    }

    #[test]
    fn every_format_becomes_two_jpegs_of_the_same_picture() {
        let picture = DynamicImage::ImageRgb8(picture(1_600, 900));
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP] {
            let source = bytes_of(&picture, format);
            let cover = cover_of(source.clone()).unwrap();
            assert_eq!((cover.width, cover.height), (640, 360), "{format:?}");
            assert_ne!(cover.jpeg, source);
            let (large, small) = (read(&cover.jpeg), read(&cover.thumb));
            assert_eq!(large.dimensions(), (640, 360));
            assert_eq!(small.dimensions(), (240, 135));
            for image in [&large, &small] {
                assert!(reddish(image.get_pixel(5, 5)), "{format:?}");
                assert!(!reddish(image.get_pixel(5, image.height() - 5)));
            }
        }
    }

    #[test]
    fn a_small_picture_keeps_its_size() {
        let cover = cover_of(bytes_of(
            &DynamicImage::ImageRgb8(picture(400, 225)),
            ImageFormat::Png,
        ))
        .unwrap();
        assert_eq!((cover.width, cover.height), (400, 225));
        assert_eq!(read(&cover.thumb).dimensions(), (240, 135));
        let narrow = cover_of(bytes_of(
            &DynamicImage::ImageRgb8(picture(220, 200)),
            ImageFormat::Png,
        ))
        .unwrap();
        assert_eq!(read(&narrow.thumb).dimensions(), (220, 200));
    }

    #[test]
    fn transparency_becomes_white() {
        let clear = RgbaImage::from_pixel(400, 300, Rgba([10, 10, 10, 0]));
        let cover = cover_of(bytes_of(&DynamicImage::ImageRgba8(clear), ImageFormat::Png)).unwrap();
        assert!(read(&cover.jpeg).get_pixel(9, 9).0.iter().all(|c| *c > 250));
    }

    /// O giro anotado no EXIF: 6 é um quarto de volta para a direita.
    #[test]
    fn the_noted_rotation_is_applied() {
        let mut exif = b"II*\0\x08\0\0\0\x01\0".to_vec();
        exif.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        let mut source = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut source, 90);
        encoder.set_exif_metadata(exif).unwrap();
        let lying = picture(900, 1_600);
        encoder
            .write_image(lying.as_raw(), 900, 1_600, ExtendedColorType::Rgb8)
            .unwrap();
        let cover = cover_of(source).unwrap();
        assert_eq!((cover.width, cover.height), (640, 360));
        // O que estava em cima foi para a direita.
        let image = read(&cover.jpeg);
        assert!(reddish(image.get_pixel(630, 180)));
        assert!(!reddish(image.get_pixel(10, 180)));
    }

    #[test]
    fn what_is_not_a_cover_is_refused() {
        let png = |w, h| bytes_of(&DynamicImage::ImageRgb8(picture(w, h)), ImageFormat::Png);
        for (source, expected) in [
            (png(100, 100), CoverError::TooSmall),
            (png(1_200, 200), CoverError::TooSmall),
            (png(300, 1_000), CoverError::TooSmall),
            (
                b"<svg xmlns='x'><script/></svg>".to_vec(),
                CoverError::Format,
            ),
            (b"GIF89a\x01\0\x01\0".to_vec(), CoverError::Format),
            (Vec::new(), CoverError::Format),
            (vec![0; MAX_SOURCE_BYTES + 1], CoverError::TooLarge),
        ] {
            assert_eq!(cover_of(source), Err(expected));
        }
        let mut cut = png(900, 500);
        cut.truncate(200);
        assert_eq!(cover_of(cut), Err(CoverError::Unreadable));
        assert_eq!(
            cover_of(vec![0xff, 0xd8, 0xff, 0xda, 0, 2]),
            Err(CoverError::Unreadable)
        );
    }

    /// Um JPEG só com o cabeçalho: SOI, um APP1 com um quadro falso dentro, o quadro
    /// e o começo de uma passada com `scanned` componentes.
    fn header(marker: u8, width: u16, height: u16, sampling: &[u8], scanned: u8) -> Vec<u8> {
        let mut out = vec![0xff, 0xd8, 0xff, 0xe1, 0, 10, 0xff, 0xc2, 0, 17, 8, 1, 1, 1];
        let count = sampling.len() as u8;
        out.extend([0xff, marker, 0, 8 + 3 * count, 8]);
        out.extend(height.to_be_bytes());
        out.extend(width.to_be_bytes());
        out.push(count);
        for (id, factors) in sampling.iter().enumerate() {
            out.extend([id as u8 + 1, *factors, 0]);
        }
        out.extend([0xff, 0xff, 0xda, 0, 3, scanned]);
        out
    }

    #[test]
    fn the_header_tells_the_cost_before_any_pixel() {
        const FULL: [u8; 3] = [0x11, 0x11, 0x11];
        const HALF: [u8; 3] = [0x22, 0x11, 0x11];
        let cost = |marker, sampling: &[u8], scanned| {
            let header = header(marker, 1_600, 1_600, sampling, scanned);
            JpegFrame::read(&header).unwrap().working_bytes()
        };
        let pixels = 1_600 * 1_600;
        // De uma passada só: apenas os pixels de saída.
        assert_eq!(cost(0xc0, &HALF, 3), pixels * 3);
        assert_eq!(cost(0xc0, &[0x11], 1), pixels);
        // Progressivo, ou plano por plano: mais 2 bytes por amostra.
        assert_eq!(cost(0xc2, &HALF, 3), pixels * 6);
        assert_eq!(cost(0xc2, &FULL, 3), pixels * 9);
        assert_eq!(cost(0xc0, &HALF, 1), pixels * 6);
        // O arquivo que mente no quadro não chega ao decodificador.
        assert_eq!(JpegFrame::read(&header(0xc0, 10, 10, &[0x00], 1)), None);
        let huge = header(0xc2, 6_000, 4_000, &HALF, 3);
        assert_eq!(cover_of(huge), Err(CoverError::TooLarge));
        let wide = header(0xc0, 9_000, 4_000, &[0x11], 1);
        assert_eq!(cover_of(wide), Err(CoverError::TooLarge));
    }

    #[test]
    fn a_huge_png_or_webp_is_refused_by_the_header() {
        let blank = DynamicImage::new_luma8(6_000, 7_000);
        assert_eq!(
            cover_of(bytes_of(&blank, ImageFormat::Png)),
            Err(CoverError::TooLarge)
        );
        let blank = DynamicImage::new_rgb8(2_400, 2_000);
        assert_eq!(
            cover_of(bytes_of(&blank, ImageFormat::WebP)),
            Err(CoverError::TooLarge)
        );
    }
}
