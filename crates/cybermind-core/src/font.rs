//! Text measurement with the bundled font. The canvas, the SVG and the PDF all
//! use these numbers, so a map wraps the same way everywhere.

use std::sync::LazyLock;

use ttf_parser::Face;
use unicode_segmentation::UnicodeSegmentation;

pub const FAMILY: &str = "IBM Plex Sans";
pub const REGULAR: &[u8] = include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf");
pub const SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf");
pub const ITALIC: &[u8] = include_bytes!("../../../assets/fonts/IBMPlexSans-Italic.ttf");
pub const SEMIBOLD_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBoldItalic.ttf");

pub const ALL: [&[u8]; 4] = [REGULAR, SEMIBOLD, ITALIC, SEMIBOLD_ITALIC];

/// Distance from the top of a line box to the baseline, relative to its height.
pub const LINE_HEIGHT: f32 = 1.35;

static FACES: LazyLock<[Face<'static>; 2]> = LazyLock::new(|| {
    [REGULAR, SEMIBOLD].map(|data| Face::parse(data, 0).expect("bundled font is valid"))
});

pub fn width(text: &str, size: f32, bold: bool) -> f32 {
    text.graphemes(true).map(|g| advance(g, size, bold)).sum()
}

/// Offset of the baseline from the top of a line box.
pub fn baseline(size: f32) -> f32 {
    let face = &FACES[0];
    let units = f32::from(face.units_per_em());
    let ascent = f32::from(face.ascender()) / units * size;
    let descent = -f32::from(face.descender()) / units * size;
    (size * LINE_HEIGHT - ascent - descent) / 2. + ascent
}

fn advance(grapheme: &str, size: f32, bold: bool) -> f32 {
    let face = &FACES[usize::from(bold)];
    let first = grapheme.chars().next().unwrap_or(' ');
    match face
        .glyph_index(first)
        .and_then(|glyph| face.glyph_hor_advance(glyph))
    {
        Some(units) => f32::from(units) / f32::from(face.units_per_em()) * size,
        // Emoji and CJK come from a fallback font and are about one em wide.
        None => size * if first as u32 >= 0x1100 { 1.15 } else { 0.6 },
    }
}

/// Breaks text into lines no wider than `max_width`, honouring explicit
/// newlines and splitting words that are too long on their own.
pub fn wrap(text: &str, size: f32, bold: bool, max_width: f32) -> Vec<String> {
    text.split('\n')
        .flat_map(|paragraph| wrap_paragraph(paragraph, size, bold, max_width))
        .collect()
}

fn wrap_paragraph(paragraph: &str, size: f32, bold: bool, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut line_width = 0.;
    for segment in paragraph.split_word_bounds() {
        let segment_width = width(segment, size, bold);
        if line_width + segment_width <= max_width {
            line.push_str(segment);
            line_width += segment_width;
            continue;
        }
        if !line.trim().is_empty() {
            lines.push(std::mem::take(&mut line).trim_end().to_owned());
            line_width = 0.;
        }
        if segment.trim().is_empty() {
            continue;
        }
        for grapheme in segment.graphemes(true) {
            let grapheme_width = advance(grapheme, size, bold);
            if line_width + grapheme_width > max_width && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                line_width = 0.;
            }
            line.push_str(grapheme);
            line_width += grapheme_width;
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line.trim_end().to_owned());
    }
    lines
}
