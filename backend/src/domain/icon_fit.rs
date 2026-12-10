//! Como a tela encaixa um logo no círculo (`docs/icones.md` § Encaixe), decidido
//! pelo servidor **ao guardar** o logo:
//!
//! - **`bleed`**: o logo tem fundo próprio e cobre o círculo inteiro. É o SVG
//!   cujo primeiro elemento que pinta cobre a `viewBox` (todo SVG da brapi
//!   começa por um retângulo do tamanho do desenho) e o PNG com os quatro
//!   cantos opacos.
//! - **`inset`**: o logo é transparente e a tela o pousa numa placa, com
//!   margem. A placa é **clara** para marca escura e **escura** para marca
//!   clara, pela luminância média da marca: dos pixels opacos no PNG, das cores
//!   de preenchimento no SVG.
//!
//! O ponto de corte da placa ([`PLATE_SPLIT`]) é a luminância em que as duas
//! placas da tela dariam o mesmo contraste com a marca: acima dele a placa
//! escura contrasta mais, abaixo, a clara.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// Os dois modos de encaixe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Bleed,
    Inset,
}

impl Fit {
    pub fn as_str(self) -> &'static str {
        match self {
            Fit::Bleed => "bleed",
            Fit::Inset => "inset",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Fit::Bleed, Fit::Inset]
            .into_iter()
            .find(|f| f.as_str() == value)
    }
}

/// A placa por baixo do logo `inset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plate {
    /// Placa clara, para marca escura.
    Light,
    /// Placa escura, para marca clara.
    Dark,
}

impl Plate {
    pub fn as_str(self) -> &'static str {
        match self {
            Plate::Light => "light",
            Plate::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Plate::Light, Plate::Dark]
            .into_iter()
            .find(|p| p.as_str() == value)
    }
}

/// O encaixe de um logo: `plate` só existe no `inset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    pub fit: Fit,
    pub plate: Option<Plate>,
}

impl Framing {
    pub const BLEED: Framing = Framing {
        fit: Fit::Bleed,
        plate: None,
    };

    pub fn inset(plate: Plate) -> Self {
        Framing {
            fit: Fit::Inset,
            plate: Some(plate),
        }
    }

    /// O padrão de quem ainda não foi decidido (logo guardado antes do
    /// encaixe existir): o SVG da brapi tem fundo próprio; o PNG de terceiro
    /// costuma ser transparente com marca escura.
    pub fn default_for(content_type: &str) -> Self {
        if content_type == "image/svg+xml" {
            Framing::BLEED
        } else {
            Framing::inset(Plate::Light)
        }
    }
}

/// Luminância relativa (WCAG) em que a placa clara do tema escuro (`#e4e8f1`,
/// L ≈ 0,806) e a placa escura (`#1a2034`, L ≈ 0,015) dão o mesmo contraste:
/// `(0,806 + 0,05) ÷ (L + 0,05) = (L + 0,05) ÷ (0,015 + 0,05)` → L ≈ 0,186.
/// Usa a placa clara do tema escuro (a mais apagada), a conta mais exigente.
pub const PLATE_SPLIT: f64 = 0.186;
/// Alfa a partir do qual um pixel de canto conta como opaco (0 a 255).
pub const OPAQUE_CORNER: u8 = 250;
/// Alfa a partir do qual um pixel entra na média da marca.
pub const OPAQUE_MARK: u8 = 128;

/// A placa pela luminância média da marca; sem marca medida, a clara (a marca
/// sem cor declarada é preta).
pub fn plate_for(luminance: Option<f64>) -> Plate {
    match luminance {
        Some(l) if l >= PLATE_SPLIT => Plate::Dark,
        _ => Plate::Light,
    }
}

fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Luminância relativa de uma cor sRGB, de 0 (preto) a 1 (branco).
pub fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// O encaixe de uma imagem em RGBA de 8 bits (`width × height × 4` bytes).
pub fn raster_framing(width: u32, height: u32, rgba: &[u8]) -> Framing {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return Framing::inset(Plate::Light);
    }
    let alpha = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)];
    if corners.iter().all(|&(x, y)| alpha(x, y) >= OPAQUE_CORNER) {
        return Framing::BLEED;
    }
    let (mut total, mut count) = (0.0_f64, 0_u64);
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] >= OPAQUE_MARK {
            total += relative_luminance(pixel[0], pixel[1], pixel[2]);
            count += 1;
        }
    }
    let mean = (count > 0).then(|| total / count as f64);
    Framing::inset(plate_for(mean))
}

// ------------------------------------------------------------------- SVG --

/// Elementos que não desenham por si (o que há dentro deles só aparece por
/// referência).
const NON_RENDERING: &[&str] = &[
    "defs",
    "clipPath",
    "linearGradient",
    "radialGradient",
    "mask",
    "pattern",
    "symbol",
];
const SHAPES: &[&str] = &[
    "path", "rect", "circle", "ellipse", "polygon", "polyline", "line",
];

/// A caixa da `viewBox`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewBox {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl ViewBox {
    /// Folga das comparações: 1% do lado maior.
    fn slack(&self) -> f64 {
        self.width.max(self.height) * 0.01
    }

    /// A caixa `[x0, x1] × [y0, y1]` cobre a `viewBox`.
    fn covered_by(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
        let e = self.slack();
        x0 <= self.x + e
            && y0 <= self.y + e
            && x1 >= self.x + self.width - e
            && y1 >= self.y + self.height - e
    }
}

/// O que um `<g>` passa para os filhos.
#[derive(Debug, Clone, Default)]
struct Inherited {
    fill: Option<String>,
    stroke: Option<String>,
    transformed: bool,
    hidden: bool,
}

fn attributes(e: &BytesStart<'_>) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .filter_map(|a| {
            let key = a.key.as_ref().to_owned();
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()?
                .into_owned();
            Some((key, value))
        })
        .collect()
}

fn attribute<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.trim())
}

/// Uma propriedade de pintura: o atributo ou a declaração em `style`.
fn paint_property(attrs: &[(String, String)], name: &str) -> Option<String> {
    let from_style = attribute(attrs, "style").and_then(|style| {
        style.split(';').find_map(|declaration| {
            let (key, value) = declaration.split_once(':')?;
            (key.trim() == name).then(|| value.trim().to_owned())
        })
    });
    from_style.or_else(|| attribute(attrs, name).map(str::to_owned))
}

fn is_zero(value: Option<String>) -> bool {
    value
        .and_then(|v| v.trim().parse::<f64>().ok())
        .is_some_and(|v| v <= 0.0)
}

fn paints(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        let v = v.trim();
        !v.is_empty() && v != "none" && v != "transparent"
    })
}

/// Os números de uma lista (`viewBox`, `points`).
fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse::<f64>().ok())
        .collect()
}

/// Um comprimento em unidades do desenho, ou percentual da referência.
fn length(value: Option<&str>, reference: f64) -> Option<f64> {
    let value = value?.trim();
    match value.strip_suffix('%') {
        Some(percent) => percent
            .trim()
            .parse::<f64>()
            .ok()
            .map(|p| p * reference / 100.0),
        None => value.trim_end_matches("px").parse::<f64>().ok(),
    }
}

fn view_box(attrs: &[(String, String)]) -> Option<ViewBox> {
    if let Some(raw) = attribute(attrs, "viewBox") {
        if let [x, y, width, height] = numbers(raw)[..] {
            return (width > 0.0 && height > 0.0).then_some(ViewBox {
                x,
                y,
                width,
                height,
            });
        }
        return None;
    }
    let width = length(attribute(attrs, "width"), 0.0)?;
    let height = length(attribute(attrs, "height"), 0.0)?;
    (width > 0.0 && height > 0.0).then_some(ViewBox {
        x: 0.0,
        y: 0.0,
        width,
        height,
    })
}

/// Os vértices do primeiro contorno de um `d` feito só de retas (`M`, `L`,
/// `H`, `V`, `Z`, absolutos ou relativos). `None` com curva, arco ou outro
/// comando: aí o contorno não é tratado como retângulo.
fn path_vertices(d: &str) -> Option<Vec<(f64, f64)>> {
    first_contour(&path_tokens(d)?)
}

/// Uma peça do `d`: a letra de um comando ou um número.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PathToken {
    Command(char),
    Number(f64),
}

/// O que fazer com um caractere diante do número que está sendo lido.
enum Step {
    /// O caractere continua o número.
    Push,
    /// O número acaba aqui e o caractere começa outro.
    FlushThenPush,
    /// O número acaba e vem um comando.
    Command,
    /// Separador (espaço, vírgula): só fecha o número.
    Separator,
    /// Expoente sem mantissa: o `d` está malformado.
    Invalid,
}

fn number_step(number: &str, c: char) -> Step {
    if c == 'e' || c == 'E' {
        return if number.is_empty() {
            Step::Invalid
        } else {
            Step::Push
        };
    }
    if c.is_ascii_digit() || (c == '.' && !number.contains('.')) {
        return Step::Push;
    }
    if c == '.' {
        return Step::FlushThenPush;
    }
    if c == '-' || c == '+' {
        // O sinal começa outro número, salvo logo depois do expoente.
        let starts_new = !number.is_empty() && !number.ends_with(['e', 'E']);
        return if starts_new {
            Step::FlushThenPush
        } else {
            Step::Push
        };
    }
    if c.is_ascii_alphabetic() {
        Step::Command
    } else {
        Step::Separator
    }
}

fn flush_number(number: &mut String, tokens: &mut Vec<PathToken>) -> Option<()> {
    if !number.is_empty() {
        tokens.push(PathToken::Number(number.parse::<f64>().ok()?));
        number.clear();
    }
    Some(())
}

/// Os comandos e os números do `d`, na ordem; `None` com número malformado.
fn path_tokens(d: &str) -> Option<Vec<PathToken>> {
    let mut tokens = Vec::new();
    let mut number = String::new();
    for c in d.chars() {
        match number_step(&number, c) {
            Step::Push => number.push(c),
            Step::FlushThenPush => {
                flush_number(&mut number, &mut tokens)?;
                number.push(c);
            }
            Step::Command => {
                flush_number(&mut number, &mut tokens)?;
                tokens.push(PathToken::Command(c));
            }
            Step::Separator => flush_number(&mut number, &mut tokens)?,
            Step::Invalid => return None,
        }
    }
    flush_number(&mut number, &mut tokens)?;
    Some(tokens)
}

/// Anda os comandos até o fim do primeiro contorno (`Z` ou um novo `M`).
fn first_contour(tokens: &[PathToken]) -> Option<Vec<(f64, f64)>> {
    let mut points = Vec::new();
    let mut at = (0.0_f64, 0.0_f64);
    let mut command = ' ';
    let mut i = 0;
    while i < tokens.len() {
        if let PathToken::Command(c) = tokens[i] {
            let closes = c == 'Z' || c == 'z';
            // Começou outro contorno: o primeiro acabou.
            let starts_another = (c == 'M' || c == 'm') && !points.is_empty();
            if closes || starts_another {
                return Some(points);
            }
            command = c;
            i += 1;
            continue;
        }
        at = line_to(command, at, tokens, &mut i)?;
        points.push(at);
        // Depois do primeiro par, `M` vira `L` (e `m`, `l`).
        command = match command {
            'M' => 'L',
            'm' => 'l',
            other => other,
        };
    }
    Some(points)
}

/// O ponto seguinte do comando de reta atual, lendo os números a partir de
/// `i`; `None` com comando que não é reta ou número faltando.
fn line_to(
    command: char,
    (x, y): (f64, f64),
    tokens: &[PathToken],
    i: &mut usize,
) -> Option<(f64, f64)> {
    let mut next = || match tokens.get(*i) {
        Some(PathToken::Number(n)) => {
            *i += 1;
            Some(*n)
        }
        _ => None,
    };
    Some(match command {
        'M' | 'L' => (next()?, next()?),
        'm' | 'l' => (x + next()?, y + next()?),
        'H' => (next()?, y),
        'h' => (x + next()?, y),
        'V' => (x, next()?),
        'v' => (x, y + next()?),
        _ => return None,
    })
}

/// Os vértices formam um retângulo alinhado aos eixos que cobre a `viewBox`:
/// todo vértice é um canto da caixa deles, os quatro cantos aparecem e a caixa
/// cobre a `viewBox`.
fn rectangle_covers(points: &[(f64, f64)], vb: &ViewBox) -> bool {
    if points.len() < 4 {
        return false;
    }
    let e = vb.slack();
    let x0 = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let x1 = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let y0 = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let y1 = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let near = |a: f64, b: f64| (a - b).abs() <= e;
    let corner_of =
        |&(x, y): &(f64, f64)| (near(x, x0) || near(x, x1)) && (near(y, y0) || near(y, y1));
    let has = |cx: f64, cy: f64| points.iter().any(|&(x, y)| near(x, cx) && near(y, cy));
    points.iter().all(corner_of)
        && has(x0, y0)
        && has(x1, y0)
        && has(x0, y1)
        && has(x1, y1)
        && vb.covered_by(x0, y0, x1, y1)
}

/// O círculo (ou a elipse) de centro `(cx, cy)` cobre o círculo da moldura (o
/// inscrito na `viewBox`): a tela só mostra esse círculo.
fn round_covers(cx: f64, cy: f64, rx: f64, ry: f64, vb: &ViewBox) -> bool {
    let e = vb.slack();
    let centered =
        (cx - (vb.x + vb.width / 2.0)).abs() <= e && (cy - (vb.y + vb.height / 2.0)).abs() <= e;
    let radius = vb.width.min(vb.height) / 2.0;
    centered && rx >= radius - e && ry >= radius - e
}

/// A forma cobre a `viewBox` (no círculo, o círculo da moldura).
fn shape_covers(name: &str, attrs: &[(String, String)], vb: &ViewBox) -> bool {
    let number = |key: &str, reference: f64| length(attribute(attrs, key), reference);
    match name {
        "rect" => {
            // Canto arredondado conta: a moldura redonda não mostra os cantos.
            let x = number("x", vb.width).unwrap_or(0.0);
            let y = number("y", vb.height).unwrap_or(0.0);
            match (number("width", vb.width), number("height", vb.height)) {
                (Some(w), Some(h)) => vb.covered_by(x, y, x + w, y + h),
                _ => false,
            }
        }
        "circle" => {
            let r = number("r", vb.width.min(vb.height)).unwrap_or(0.0);
            round_covers(
                number("cx", vb.width).unwrap_or(0.0),
                number("cy", vb.height).unwrap_or(0.0),
                r,
                r,
                vb,
            )
        }
        "ellipse" => round_covers(
            number("cx", vb.width).unwrap_or(0.0),
            number("cy", vb.height).unwrap_or(0.0),
            number("rx", vb.width).unwrap_or(0.0),
            number("ry", vb.height).unwrap_or(0.0),
            vb,
        ),
        "path" => attribute(attrs, "d")
            .and_then(path_vertices)
            .is_some_and(|points| rectangle_covers(&points, vb)),
        "polygon" => {
            let flat = attribute(attrs, "points").map(numbers).unwrap_or_default();
            let points: Vec<(f64, f64)> = flat
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| (p[0], p[1]))
                .collect();
            rectangle_covers(&points, vb)
        }
        _ => false,
    }
}

/// Uma cor CSS simples (`#rgb`, `#rrggbb`, `rgb(r, g, b)` e alguns nomes) em
/// RGB. Gradiente (`url(#…)`) e o que não for reconhecido ficam de fora.
fn color(value: &str) -> Option<(u8, u8, u8)> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        let digit = |i: usize, len: usize| u8::from_str_radix(hex.get(i..i + len)?, 16).ok();
        return match hex.len() {
            3 => Some((digit(0, 1)? * 17, digit(1, 1)? * 17, digit(2, 1)? * 17)),
            6 => Some((digit(0, 2)?, digit(2, 2)?, digit(4, 2)?)),
            _ => None,
        };
    }
    if let Some(inner) = v.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<f64>().ok())
            .map(|n| n.clamp(0.0, 255.0) as u8)
            .collect();
        return match parts[..] {
            [r, g, b] => Some((r, g, b)),
            _ => None,
        };
    }
    match v.as_str() {
        "black" => Some((0, 0, 0)),
        "white" => Some((255, 255, 255)),
        "red" => Some((255, 0, 0)),
        "green" => Some((0, 128, 0)),
        "blue" => Some((0, 0, 255)),
        "gray" | "grey" => Some((128, 128, 128)),
        _ => None,
    }
}

/// O que a leitura do SVG achou.
#[derive(Debug, Default)]
struct SvgScan {
    view_box: Option<ViewBox>,
    /// O primeiro elemento que pinta cobre a `viewBox`.
    first_covers: Option<bool>,
    /// A luminância de cada cor de preenchimento reconhecida.
    luminances: Vec<f64>,
}

impl SvgScan {
    fn shape(&mut self, name: &str, attrs: &[(String, String)], inherited: &Inherited) {
        let fill = paint_property(attrs, "fill").or_else(|| inherited.fill.clone());
        let stroke = paint_property(attrs, "stroke").or_else(|| inherited.stroke.clone());
        let hidden = inherited.hidden
            || is_zero(paint_property(attrs, "opacity"))
            || (is_zero(paint_property(attrs, "fill-opacity")) && !paints(stroke.as_deref()));
        // Sem `fill`, o padrão do SVG é preto.
        let fill_paints = fill.as_deref().is_none_or(|f| paints(Some(f)));
        if hidden || !(fill_paints || paints(stroke.as_deref())) {
            return;
        }
        if self.first_covers.is_none() {
            let transformed = inherited.transformed || attribute(attrs, "transform").is_some();
            let covers = fill_paints
                && !transformed
                && self
                    .view_box
                    .is_some_and(|vb| shape_covers(name, attrs, &vb));
            self.first_covers = Some(covers);
        }
        if fill_paints {
            let rgb = fill.as_deref().map_or(Some((0, 0, 0)), color);
            if let Some((r, g, b)) = rgb {
                self.luminances.push(relative_luminance(r, g, b));
            }
        }
    }
}

fn local_name(e: &BytesStart<'_>) -> String {
    e.local_name().as_ref().to_owned()
}

/// Lê o SVG (já saneado) até o fim: a `viewBox`, o primeiro desenho e as cores.
fn scan_svg(svg: &[u8]) -> Option<SvgScan> {
    let text = std::str::from_utf8(svg).ok()?;
    let mut reader = Reader::from_str(text);
    let mut scan = SvgScan::default();
    let mut stack: Vec<Inherited> = Vec::new();
    let mut skipping: usize = 0;
    loop {
        let (e, empty) = match reader.read_event().ok()? {
            Event::Eof => break,
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(_) => {
                if skipping > 0 {
                    skipping -= 1;
                } else {
                    stack.pop();
                }
                continue;
            }
            _ => continue,
        };
        let name = local_name(&e);
        if skipping > 0 || NON_RENDERING.contains(&name.as_str()) {
            if !empty {
                skipping += 1;
            }
            continue;
        }
        let attrs = attributes(&e);
        let parent = stack.last().cloned().unwrap_or_default();
        if name == "svg" && scan.view_box.is_none() {
            scan.view_box = view_box(&attrs);
        }
        if SHAPES.contains(&name.as_str()) {
            scan.shape(&name, &attrs, &parent);
        }
        if !empty {
            stack.push(Inherited {
                fill: paint_property(&attrs, "fill").or(parent.fill),
                stroke: paint_property(&attrs, "stroke").or(parent.stroke),
                transformed: parent.transformed
                    || (name != "svg" && attribute(&attrs, "transform").is_some()),
                hidden: parent.hidden || is_zero(paint_property(&attrs, "opacity")),
            });
        }
    }
    Some(scan)
}

/// O encaixe de um SVG já saneado.
pub fn svg_framing(svg: &[u8]) -> Framing {
    let Some(scan) = scan_svg(svg) else {
        return Framing::inset(Plate::Light);
    };
    if scan.first_covers == Some(true) {
        return Framing::BLEED;
    }
    let mean = (!scan.luminances.is_empty())
        .then(|| scan.luminances.iter().sum::<f64>() / scan.luminances.len() as f64);
    Framing::inset(plate_for(mean))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(body: &str) -> Vec<u8> {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 56">{body}</svg>"#)
            .into_bytes()
    }

    #[test]
    fn the_luminance_split_gives_both_plates_the_same_contrast() {
        let light = relative_luminance(0xe4, 0xe8, 0xf1);
        let dark = relative_luminance(0x1a, 0x20, 0x34);
        let contrast = |a: f64, b: f64| (a.max(b) + 0.05) / (a.min(b) + 0.05);
        let on_light = contrast(PLATE_SPLIT, light);
        let on_dark = contrast(PLATE_SPLIT, dark);
        assert!((on_light - on_dark).abs() < 0.05, "{on_light} {on_dark}");
        assert_eq!(plate_for(Some(0.0)), Plate::Light);
        assert_eq!(plate_for(Some(1.0)), Plate::Dark);
        assert_eq!(plate_for(None), Plate::Light);
    }

    #[test]
    fn a_svg_that_starts_with_a_full_background_bleeds() {
        // O desenho de fundo da brapi: um retângulo pelo caminho.
        let brapi = svg(
            r##"<path fill="#0B5FA5" d="M0 0h56v56H0z"/><path fill="#fff" d="M16 40V16h8z"/>"##,
        );
        assert_eq!(svg_framing(&brapi), Framing::BLEED);
        for background in [
            r##"<rect width="56" height="56" fill="#123"/>"##,
            r##"<rect width="100%" height="100%" rx="8" fill="#123"/>"##,
            r##"<circle cx="28" cy="28" r="28" fill="#123"/>"##,
            r##"<polygon points="0,0 56,0 56,56 0,56" fill="#123"/>"##,
            r##"<path d="M 0 0 L 56 0 L 56 56 L 0 56 Z" fill="#123"/>"##,
            r##"<path d="m0 0h56v56h-56z" fill="#123"/>"##,
            // O que não desenha não conta como primeiro: defs, título, sem tinta.
            r##"<defs><rect width="1" height="1"/></defs><path fill="none" d="M1 1h2"/><rect width="56" height="56"/>"##,
            // A cor herdada do grupo pinta.
            r##"<g fill="#0b5fa5"><path d="M0 0h56v56H0z"/></g>"##,
        ] {
            assert_eq!(
                svg_framing(&svg(background)),
                Framing::BLEED,
                "{background}"
            );
        }
    }

    #[test]
    fn a_transparent_svg_sits_on_a_plate_chosen_by_its_colors() {
        // Marca escura, sem fundo: placa clara.
        let dark = svg(r##"<path fill="#111" d="M10 10h20v20H10z"/>"##);
        assert_eq!(svg_framing(&dark), Framing::inset(Plate::Light));
        // Sem `fill`, o padrão é preto.
        let default_black = svg(r##"<path d="M10 10h20v20H10z"/>"##);
        assert_eq!(svg_framing(&default_black), Framing::inset(Plate::Light));
        // Marca branca: placa escura.
        let white = svg(r##"<path fill="#fff" d="M10 10h20v20H10z"/>"##);
        assert_eq!(svg_framing(&white), Framing::inset(Plate::Dark));
        for not_covering in [
            // Primeiro desenho menor que a viewBox.
            r##"<rect x="2" y="2" width="50" height="50" fill="#000"/><rect width="56" height="56"/>"##,
            // Fundo com transformação: não se arrisca.
            r##"<rect width="56" height="56" transform="scale(0.5)"/>"##,
            // Fundo só de contorno.
            r##"<rect width="56" height="56" fill="none" stroke="#000"/>"##,
            // Fundo transparente.
            r##"<rect width="56" height="56" opacity="0"/><path fill="#000" d="M1 1h4v4z"/>"##,
            // Caminho com curva.
            r##"<path d="M0 0C10 0 56 0 56 56H0z"/>"##,
            // Círculo fora do centro.
            r##"<circle cx="10" cy="10" r="28"/>"##,
            // Triângulo do tamanho da caixa.
            r##"<path d="M0 0h56L0 56z"/>"##,
        ] {
            assert_eq!(
                svg_framing(&svg(not_covering)).fit,
                Fit::Inset,
                "{not_covering}"
            );
        }
    }

    #[test]
    fn without_a_view_box_the_size_is_the_box() {
        let sized = br##"<svg xmlns="http://www.w3.org/2000/svg" width="56" height="56"><rect width="56" height="56" fill="#123"/></svg>"##;
        assert_eq!(svg_framing(sized), Framing::BLEED);
        let without_size =
            br##"<svg xmlns="http://www.w3.org/2000/svg"><rect width="56" height="56"/></svg>"##;
        assert_eq!(svg_framing(without_size).fit, Fit::Inset);
        assert_eq!(svg_framing(b"not xml <<<").fit, Fit::Inset);
    }

    fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..height {
            for x in 0..width {
                out.extend_from_slice(&pixel(x, y));
            }
        }
        out
    }

    #[test]
    fn a_raster_with_opaque_corners_bleeds() {
        let square = image(8, 8, |_, _| [200, 10, 10, 255]);
        assert_eq!(raster_framing(8, 8, &square), Framing::BLEED);
    }

    #[test]
    fn a_transparent_raster_gets_the_plate_of_its_mark() {
        let mark = |color: u8| {
            image(8, 8, move |x, y| {
                if (2..6).contains(&x) && (2..6).contains(&y) {
                    [color, color, color, 255]
                } else {
                    [255, 255, 255, 0]
                }
            })
        };
        assert_eq!(raster_framing(8, 8, &mark(0)), Framing::inset(Plate::Light));
        assert_eq!(
            raster_framing(8, 8, &mark(255)),
            Framing::inset(Plate::Dark)
        );
        // Um canto transparente basta para não sangrar.
        let three = image(8, 8, |x, y| {
            if x == 7 && y == 7 {
                [0, 0, 0, 0]
            } else {
                [0, 0, 0, 255]
            }
        });
        assert_eq!(raster_framing(8, 8, &three), Framing::inset(Plate::Light));
        // Nada opaco, ou tamanho que não fecha: a placa clara.
        let empty = image(4, 4, |_, _| [255, 255, 255, 0]);
        assert_eq!(raster_framing(4, 4, &empty), Framing::inset(Plate::Light));
        assert_eq!(raster_framing(4, 4, &[0; 3]), Framing::inset(Plate::Light));
    }

    #[test]
    fn the_codes_round_trip_and_unknown_types_get_a_default() {
        for fit in [Fit::Bleed, Fit::Inset] {
            assert_eq!(Fit::parse(fit.as_str()), Some(fit));
        }
        for plate in [Plate::Light, Plate::Dark] {
            assert_eq!(Plate::parse(plate.as_str()), Some(plate));
        }
        assert_eq!(Fit::parse("cover"), None);
        assert_eq!(Framing::default_for("image/svg+xml"), Framing::BLEED);
        assert_eq!(
            Framing::default_for("image/png"),
            Framing::inset(Plate::Light)
        );
    }

    #[test]
    fn colors_are_read_in_the_simple_forms() {
        assert_eq!(color("#fff"), Some((255, 255, 255)));
        assert_eq!(color("#0B5FA5"), Some((11, 95, 165)));
        assert_eq!(color("rgb(1, 2, 3)"), Some((1, 2, 3)));
        assert_eq!(color("Black"), Some((0, 0, 0)));
        assert_eq!(color("url(#a)"), None);
        assert_eq!(color("#12"), None);
    }

    #[test]
    fn path_numbers_split_on_signs_and_dots() {
        assert_eq!(
            path_vertices("M0-1.5L2,3z"),
            Some(vec![(0.0, -1.5), (2.0, 3.0)])
        );
        assert_eq!(
            path_vertices("M.5.5L1 1z"),
            Some(vec![(0.5, 0.5), (1.0, 1.0)])
        );
        assert_eq!(
            path_vertices("M0 0h1e1v1E1z"),
            Some(vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)])
        );
        assert_eq!(path_vertices("M0 0Q1 1 2 2z"), None);
        assert_eq!(path_vertices("M0 0L-z"), None);
    }
}
