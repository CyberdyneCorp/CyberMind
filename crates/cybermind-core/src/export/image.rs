//! SVG from the scene, and PNG and PDF from the SVG.

use std::fmt::Write;
use std::sync::{Arc, LazyLock};

use anyhow::{Context, Result, ensure};
use resvg::{tiny_skia, usvg};

use super::xml_escape;
use crate::color::Color;
use crate::font;
use crate::geometry::{Rect, pt};
use crate::math::Formula;
use crate::scene::{Primitive, Scene, Segment, Stroke, TextRun};

const MARGIN: f32 = 40.;
/// Largest side of a PNG in pixels; bigger maps are scaled down to fit.
const MAX_PIXELS: f32 = 12_000.;

pub fn svg(scene: &Scene) -> String {
    // Whole units, so the background covers the outermost pixels completely.
    let content = scene.bounds().inflate(MARGIN, MARGIN);
    let bounds = Rect::from_corners(
        pt(content.x.floor(), content.y.floor()),
        pt(content.right().ceil(), content.bottom().ceil()),
    );
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"{x:.1} {y:.1} {w:.1} {h:.1}\" font-family=\"'{family}', system-ui, sans-serif\">\n",
        x = bounds.x,
        y = bounds.y,
        w = bounds.w,
        h = bounds.h,
        family = font::FAMILY,
    );
    let _ = writeln!(
        out,
        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\"{}/>",
        bounds.x,
        bounds.y,
        bounds.w,
        bounds.h,
        paint("fill", Some(scene.background)),
    );
    for item in &scene.items {
        svg_item(item, &mut out);
    }
    out.push_str("</svg>\n");
    out
}

fn svg_item(item: &Primitive, out: &mut String) {
    let _ = match item {
        Primitive::Rect {
            rect,
            radius,
            fill,
            stroke,
        } => writeln!(
            out,
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{radius:.2}\"{}{}/>",
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            paint("fill", *fill),
            stroke_attributes(stroke),
        ),
        Primitive::Path {
            segments,
            fill,
            stroke,
        } => writeln!(
            out,
            "<path d=\"{}\"{}{}/>",
            path_data(segments),
            paint("fill", *fill),
            stroke_attributes(stroke),
        ),
        Primitive::Text(run) => writeln!(out, "{}", svg_text(run)),
        Primitive::Image { rect, picture } => writeln!(
            out,
            "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" preserveAspectRatio=\"none\" href=\"{}\"/>",
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            picture.data_uri(),
        ),
    };
}

/// A formula by itself. `size` is that of the text, in CSS units such as
/// `1em` or `16px`, and `color` any CSS colour.
pub(crate) fn formula(formula: &Formula, latex: &str, size: (f32, &str), color: &str) -> String {
    // Coordinates are written with two decimals, too few for em.
    const UNIT: f32 = 100.;
    let (number, unit) = size;
    let height = formula.ascent + formula.descent;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"math\" role=\"img\" aria-label=\"{label}\" width=\"{w:.3}{unit}\" height=\"{h:.3}{unit}\" viewBox=\"0 {y:.1} {vw:.1} {vh:.1}\" style=\"vertical-align:{below:.3}{unit}\">",
        label = xml_escape(latex),
        w = formula.width * number,
        h = height * number,
        y = -formula.ascent * UNIT,
        vw = formula.width * UNIT,
        vh = height * UNIT,
        below = -formula.descent * number,
    );
    for shape in &formula.shapes {
        let segments = shape.segments.iter().map(|s| s.placed(pt(0., 0.), UNIT));
        let data = path_data(&segments.collect::<Vec<_>>());
        let own = shape.color.map(Color::rgb_hex);
        let color = own.as_deref().unwrap_or(color);
        let paint = match shape.line {
            Some(width) => format!(
                "fill=\"none\" stroke=\"{color}\" stroke-width=\"{:.2}\"",
                width * UNIT
            ),
            None => format!("fill=\"{color}\""),
        };
        let _ = write!(out, "<path d=\"{data}\" {paint}/>");
    }
    out.push_str("</svg>");
    out
}

fn svg_text(run: &TextRun) -> String {
    let mut attributes = String::new();
    if run.bold {
        attributes.push_str(" font-weight=\"600\"");
    }
    if run.italic {
        attributes.push_str(" font-style=\"italic\"");
    }
    if run.strike {
        attributes.push_str(" text-decoration=\"line-through\"");
    }
    format!(
        "<text x=\"{:.2}\" y=\"{:.2}\" font-size=\"{:.2}\" xml:space=\"preserve\"{attributes}{}>{}</text>",
        run.at.x,
        run.at.y,
        run.size,
        paint("fill", Some(run.color)),
        xml_escape(&run.text),
    )
}

fn paint(name: &str, color: Option<Color>) -> String {
    match color {
        None => format!(" {name}=\"none\""),
        Some(color) if color.a == 255 => format!(" {name}=\"{}\"", color.rgb_hex()),
        Some(color) => format!(
            " {name}=\"{}\" {name}-opacity=\"{:.3}\"",
            color.rgb_hex(),
            color.opacity()
        ),
    }
}

fn stroke_attributes(stroke: &Option<Stroke>) -> String {
    let Some(stroke) = stroke else {
        return String::new();
    };
    let dash = if stroke.dashed {
        " stroke-dasharray=\"6 5\""
    } else {
        ""
    };
    format!(
        "{} stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}",
        paint("stroke", Some(stroke.color)),
        stroke.width
    )
}

fn path_data(segments: &[Segment]) -> String {
    let mut data = String::new();
    for segment in segments {
        let _ = match segment {
            Segment::Move(p) => write!(data, "M{:.2} {:.2}", p.x, p.y),
            Segment::Line(p) => write!(data, "L{:.2} {:.2}", p.x, p.y),
            Segment::Cubic(a, b, c) => write!(
                data,
                "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                a.x, a.y, b.x, b.y, c.x, c.y
            ),
            Segment::Close => write!(data, "Z"),
        };
    }
    data
}

fn font_database() -> usvg::fontdb::Database {
    let mut fonts = usvg::fontdb::Database::new();
    for data in font::ALL {
        fonts.load_font_data(data.to_vec());
    }
    // Emoji and scripts the bundled font lacks come from the system, when
    // there is one. In the browser they are missing from PNG and PDF files.
    #[cfg(not(target_family = "wasm"))]
    fonts.load_system_fonts();
    // This macOS font claims every character and draws placeholder boxes.
    let placeholders: Vec<_> = fonts
        .faces()
        .filter(|face| face.post_script_name.contains("LastResort"))
        .map(|face| face.id)
        .collect();
    for id in placeholders {
        fonts.remove_face(id);
    }
    fonts.set_sans_serif_family(font::FAMILY);
    fonts
}

pub(crate) static OPTIONS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| usvg::Options {
    font_family: font::FAMILY.to_owned(),
    fontdb: Arc::new(font_database()),
    // Images are always embedded. An SVG from elsewhere could name any file
    // on this computer, which must not end up in an export.
    image_href_resolver: usvg::ImageHrefResolver {
        resolve_string: Box::new(|_, _| None),
        ..Default::default()
    },
    ..Default::default()
});

fn parse(scene: &Scene) -> Result<usvg::Tree> {
    usvg::Tree::from_str(&svg(scene), &OPTIONS).context("the map could not be rendered")
}

pub fn png(scene: &Scene, scale: f32) -> Result<Vec<u8>> {
    rasterize(&parse(scene)?, scale)
}

/// A formula for text of `size` pixels, on a transparent background.
pub(crate) fn formula_png(shape: &Formula, size: f32, color: Color) -> Result<Vec<u8>> {
    let svg = formula(shape, "", (size, "px"), &color.rgb_hex());
    rasterize(&usvg::Tree::from_str(&svg, &OPTIONS)?, 3.)
}

fn rasterize(tree: &usvg::Tree, scale: f32) -> Result<Vec<u8>> {
    let size = tree.size();
    let scale = scale.min(MAX_PIXELS / size.width().max(size.height()));
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    ensure!(width > 0 && height > 0, "there is nothing to export");
    let mut pixmap = tiny_skia::Pixmap::new(width, height).context("the image is too large")?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Ok(pixmap.encode_png()?)
}

pub fn pdf(scene: &Scene) -> Result<Vec<u8>> {
    pdf_of(&parse(scene)?).map_err(|error| anyhow::anyhow!("the PDF could not be written: {error}"))
}

fn pdf_of(tree: &usvg::Tree) -> Result<Vec<u8>, svg2pdf::ConversionError> {
    use svg2pdf::ConversionError::{InvalidFont, SubsetError};
    let convert = |embed_text| {
        let options = svg2pdf::ConversionOptions {
            embed_text,
            ..Default::default()
        };
        svg2pdf::to_pdf(tree, options, svg2pdf::PageOptions::default())
    };
    match convert(true) {
        // Fonts of pictures, such as the emoji of most Linux systems, cannot
        // be embedded. Drawing the text looks the same but cannot be searched.
        Err(SubsetError(_) | InvalidFont(_)) => convert(false),
        done => done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lacks one of the tables that are needed to embed a font. The emoji font
    /// of most Linux systems lacks others.
    fn incomplete_font() -> Vec<u8> {
        let mut data = font::ALL[0].to_vec();
        let tag = data.windows(4).position(|tag| tag == b"hmtx").unwrap();
        data[tag..tag + 4].copy_from_slice(b"none");
        data
    }

    #[test]
    fn a_font_that_cannot_be_embedded_does_not_stop_the_pdf() {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_font_data(incomplete_font());
        let options = usvg::Options {
            fontdb: Arc::new(fonts),
            ..Default::default()
        };
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='90' height='30'>\
                   <text y='20' font-family='IBM Plex Sans'>Hi</text></svg>";
        let tree = usvg::Tree::from_str(svg, &options).unwrap();
        let plain = svg2pdf::to_pdf(&tree, Default::default(), Default::default());
        assert!(plain.is_err(), "the font has to be one that fails");
        assert!(pdf_of(&tree).unwrap().starts_with(b"%PDF"));
    }
}
