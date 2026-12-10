//! O logo PNG (o dos EUA, de um terceiro): o que o Prumo aceita guardar e
//! servir do próprio domínio.
//!
//! Como o SVG da brapi (`domain::icon`), o PNG nunca é repassado como chegou:
//! este módulo o **decodifica com limite de memória e escreve de novo**, só os
//! pixels (RGBA de 8 bits), sem nenhum bloco do arquivo de fora (texto, perfil
//! de cor, dado privado, quadros de animação). Arquivo grande demais, imagem
//! maior que [`MAX_SIDE`] ou que não decodifica é recusado inteiro, e o ativo
//! fica com as iniciais.
//!
//! O encaixe (`domain::icon_fit`) sai dos mesmos pixels.

use std::io::Cursor;

use crate::domain::icon_fit::{raster_framing, Framing};

/// Maior PNG aceito, de fora e depois de reescrito: o mesmo teto do banco
/// (`asset_icons.bytes`). Os logos da Financial Modeling Prep têm de 1 a 35 kB.
pub const MAX_PNG_BYTES: usize = 128 * 1024;
/// Maior lado aceito, em pixels (os logos de lá têm 100 ou 250).
pub const MAX_SIDE: u32 = 1024;
/// Memória máxima da decodificação.
const DECODE_LIMIT: usize = 16 * 1024 * 1024;
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PngError {
    #[error("png grande demais ({0} bytes)")]
    TooLarge(usize),
    #[error("o arquivo nao e um png")]
    NotPng,
    #[error("imagem de {0}x{1} pixels fora do limite")]
    Dimensions(u32, u32),
    #[error("png que nao decodifica: {0}")]
    Decode(String),
}

/// O PNG reescrito e o encaixe dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanPng {
    pub bytes: Vec<u8>,
    pub framing: Framing,
}

fn decode_error(error: impl std::fmt::Display) -> PngError {
    PngError::Decode(error.to_string().chars().take(120).collect())
}

/// Os pixels em RGBA de 8 bits, a partir da saída do decodificador (já
/// expandida para 8 bits: cinza, cinza com alfa, RGB ou RGBA).
fn to_rgba(color: png::ColorType, data: &[u8]) -> Result<Vec<u8>, PngError> {
    let rgba = match color {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err(PngError::Decode("paleta nao expandida".into())),
    };
    Ok(rgba)
}

/// Lê o PNG e devolve outro, só com os pixels, e o encaixe.
pub fn sanitize_png(input: &[u8]) -> Result<CleanPng, PngError> {
    if input.len() > MAX_PNG_BYTES {
        return Err(PngError::TooLarge(input.len()));
    }
    if !input.starts_with(&SIGNATURE) {
        return Err(PngError::NotPng);
    }
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(input),
        png::Limits {
            bytes: DECODE_LIMIT,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let (width, height) = {
        let info = decoder.read_header_info().map_err(decode_error)?;
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(PngError::Dimensions(width, height));
    }
    let mut reader = decoder.read_info().map_err(decode_error)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| PngError::Decode("tamanho do quadro".into()))?;
    let mut buffer = vec![0; size];
    let frame = reader.next_frame(&mut buffer).map_err(decode_error)?;
    if frame.bit_depth != png::BitDepth::Eight {
        return Err(PngError::Decode("profundidade fora de 8 bits".into()));
    }
    let data = buffer
        .get(..frame.buffer_size())
        .ok_or_else(|| PngError::Decode("quadro curto".into()))?;
    let rgba = to_rgba(frame.color_type, data)?;
    let framing = raster_framing(width, height, &rgba);

    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        let mut writer = encoder.write_header().map_err(decode_error)?;
        writer.write_image_data(&rgba).map_err(decode_error)?;
        writer.finish().map_err(decode_error)?;
    }
    if bytes.len() > MAX_PNG_BYTES {
        return Err(PngError::TooLarge(bytes.len()));
    }
    Ok(CleanPng { bytes, framing })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::icon_fit::{Fit, Plate};

    /// Um PNG feito aqui, com um bloco de texto que a reescrita tem de tirar.
    fn encode(
        width: u32,
        height: u32,
        color: png::ColorType,
        pixels: &[u8],
        text: Option<&str>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(color);
            encoder.set_depth(png::BitDepth::Eight);
            if let Some(text) = text {
                encoder
                    .add_text_chunk("Comment".to_owned(), text.to_owned())
                    .unwrap();
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(pixels).unwrap();
            writer.finish().unwrap();
        }
        out
    }

    fn decoded(bytes: &[u8]) -> (u32, u32, png::ColorType, Vec<u8>) {
        let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
        let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut buffer).unwrap();
        buffer.truncate(frame.buffer_size());
        (frame.width, frame.height, frame.color_type, buffer)
    }

    #[test]
    fn a_logo_is_rewritten_with_only_its_pixels() {
        // Marca preta num fundo transparente, 4×4.
        let mut pixels = vec![0u8; 4 * 4 * 4];
        for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if [5, 6, 9, 10].contains(&i) {
                pixel.copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        let original = encode(
            4,
            4,
            png::ColorType::Rgba,
            &pixels,
            Some("<script>x</script>"),
        );
        let clean = sanitize_png(&original).unwrap();
        assert!(!clean.bytes.windows(6).any(|w| w == b"script"));
        assert!(!clean.bytes.windows(4).any(|w| w == b"tEXt"));
        let (w, h, color, data) = decoded(&clean.bytes);
        assert_eq!((w, h, color), (4, 4, png::ColorType::Rgba));
        assert_eq!(data, pixels);
        assert_eq!(clean.framing, Framing::inset(Plate::Light));
        // Reescrever de novo dá o mesmo arquivo.
        assert_eq!(sanitize_png(&clean.bytes).unwrap().bytes, clean.bytes);
    }

    #[test]
    fn every_color_type_becomes_rgba() {
        let rgb = encode(2, 2, png::ColorType::Rgb, &[10, 20, 30].repeat(4), None);
        let clean = sanitize_png(&rgb).unwrap();
        assert_eq!(decoded(&clean.bytes).3, [10, 20, 30, 255].repeat(4));
        // Opaco nos quatro cantos: sangra.
        assert_eq!(clean.framing.fit, Fit::Bleed);
        let gray = encode(2, 2, png::ColorType::Grayscale, &[200; 4], None);
        assert_eq!(
            decoded(&sanitize_png(&gray).unwrap().bytes).3,
            [200, 200, 200, 255].repeat(4)
        );
        let gray_alpha = encode(
            2,
            2,
            png::ColorType::GrayscaleAlpha,
            &[255, 0].repeat(4),
            None,
        );
        let clean = sanitize_png(&gray_alpha).unwrap();
        assert_eq!(decoded(&clean.bytes).3, [255, 255, 255, 0].repeat(4));
        assert_eq!(clean.framing, Framing::inset(Plate::Light));
    }

    #[test]
    fn what_is_not_a_small_png_is_refused() {
        assert_eq!(sanitize_png(b"<svg/>"), Err(PngError::NotPng));
        assert_eq!(sanitize_png(&[]), Err(PngError::NotPng));
        let big = vec![0u8; MAX_PNG_BYTES + 1];
        assert_eq!(
            sanitize_png(&big),
            Err(PngError::TooLarge(MAX_PNG_BYTES + 1))
        );
        // Só a assinatura, ou o arquivo cortado: não decodifica.
        assert!(matches!(sanitize_png(&SIGNATURE), Err(PngError::Decode(_))));
        let whole = encode(2, 2, png::ColorType::Rgb, &[1; 12], None);
        assert!(matches!(
            sanitize_png(&whole[..whole.len() - 20]),
            Err(PngError::Decode(_))
        ));
        // Lado acima do limite: recusado antes de alocar os pixels.
        let wide = encode(
            MAX_SIDE + 1,
            1,
            png::ColorType::Grayscale,
            &vec![0; (MAX_SIDE + 1) as usize],
            None,
        );
        assert_eq!(
            sanitize_png(&wide),
            Err(PngError::Dimensions(MAX_SIDE + 1, 1))
        );
    }
}
