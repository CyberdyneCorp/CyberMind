//! LaTeX in titles: `$…$` within a line of text, `$$…$$` in display style.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow, ensure};
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_types::display_item::DisplayItem;
use ratex_types::math_style::MathStyle;
use ratex_types::path_command::PathCommand;
use ttf_parser::{Face, OutlineBuilder};

use crate::color::Color;
use crate::geometry::{Point, pt};
use crate::scene::Segment;

/// KaTeX's letters are small; this matches their height to the title font.
const SCALE: f32 = 1.2;
/// Limits for formulas from files, in characters and in em.
const MAX_LENGTH: usize = 4000;
const MAX_SIDE: f32 = 250.;
/// Width in em of the few lines that are not filled shapes.
const LINE: f32 = 0.04;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    Math(Math<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Math<'a> {
    pub latex: &'a str,
    /// Large, with limits above and below, rather than flat.
    pub display: bool,
    /// The formula with its dollar signs.
    pub source: &'a str,
}

/// Splits a title into text and formulas. Prices stay text: a formula has no
/// space inside its dollar signs, and no digit right after them.
/// `\$` is always a dollar sign.
pub fn pieces(title: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut text = 0;
    let mut at = 0;
    while let Some(found) = title[at..].find(['$', '\\']) {
        at += found;
        if title[at..].starts_with('\\') {
            let escaped = title[at + 1..].chars().next().map_or(0, char::len_utf8);
            at += 1 + escaped;
            continue;
        }
        let Some(math) = math_at(title, at) else {
            at += title[at..].bytes().take_while(|b| *b == b'$').count();
            continue;
        };
        if text < at {
            pieces.push(Piece::Text(&title[text..at]));
        }
        at += math.source.len();
        text = at;
        pieces.push(Piece::Math(math));
    }
    if text < title.len() {
        pieces.push(Piece::Text(&title[text..]));
    }
    pieces
}

fn math_at(title: &str, start: usize) -> Option<Math<'_>> {
    // `$n$th` is a formula, `$HOME/$USER` and `$5-$10` are not.
    let ends = |c: Option<char>| !c.is_some_and(|c| c.is_numeric() || c.is_uppercase());
    let starts = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
    let display = title[start..].starts_with("$$");
    let mark = if display { "$$" } else { "$" };
    let body = &title[start + mark.len()..];
    let end = closing(body, mark)?;
    let latex = &body[..end];
    let source = &title[start..start + end + 2 * mark.len()];
    let tight = display || latex.trim() == latex;
    let apart = display
        || (starts(title[..start].chars().next_back())
            && ends(body[end + mark.len()..].chars().next()));
    (tight && apart && !latex.trim().is_empty()).then_some(Math {
        latex,
        display,
        source,
    })
}

fn closing(body: &str, mark: &str) -> Option<usize> {
    let mut escaped = false;
    body.char_indices().find_map(|(index, c)| {
        let found = !escaped && body[index..].starts_with(mark);
        escaped = c == '\\' && !escaped;
        found.then_some(index)
    })
}

/// Text outside formulas as it is shown.
pub fn plain(text: &str) -> String {
    text.replace("\\$", "$")
}

/// Why a formula in the title cannot be shown, if there is one.
pub fn problem(title: &str) -> Option<String> {
    pieces(title).into_iter().find_map(|piece| match piece {
        Piece::Math(math) => Formula::new(math).err().map(|error| error.to_string()),
        Piece::Text(_) => None,
    })
}

/// A typeset formula. Units are em, the origin is the start of the baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub segments: Vec<Segment>,
    /// `None` is the colour of the text around it.
    pub color: Option<Color>,
    /// Width of the line for shapes that are not filled.
    pub line: Option<f32>,
}

impl Formula {
    pub fn new(math: Math) -> Result<Formula> {
        ensure!(math.latex.len() <= MAX_LENGTH, "The formula is too long");
        let nodes = ratex_parser::parse(math.latex).map_err(|error| anyhow!(error.message))?;
        let style = if math.display {
            MathStyle::Display
        } else {
            MathStyle::Text
        };
        let options = LayoutOptions {
            style,
            ..Default::default()
        };
        let root = layout(&nodes, &options);
        validate_layout(&root).map_err(|error| anyhow!("{error}"))?;
        let list = to_display_list(&root);
        let [width, ascent, descent] =
            [list.width, list.height, list.depth].map(|side| side as f32 * SCALE);
        let usable = |side: f32| side.is_finite() && side.abs() <= MAX_SIDE;
        ensure!(
            [width, ascent, descent].into_iter().all(usable),
            "The formula is too large"
        );
        let mut pen = Pen {
            baseline: list.height,
            shapes: Vec::new(),
            fonts: HashMap::new(),
        };
        for item in &list.items {
            pen.item(item)?;
        }
        Ok(Formula {
            width: width.max(0.),
            ascent: ascent.max(0.),
            descent: descent.max(0.),
            shapes: pen.shapes,
        })
    }
}

/// Turns the drawing instructions into shapes.
struct Pen {
    baseline: f64,
    shapes: Vec<Shape>,
    fonts: HashMap<String, Face<'static>>,
}

impl Pen {
    fn at(&self, x: f64, y: f64) -> Point {
        pt(x as f32 * SCALE, (y - self.baseline) as f32 * SCALE)
    }

    fn item(&mut self, item: &DisplayItem) -> Result<()> {
        match item {
            DisplayItem::GlyphPath {
                x,
                y,
                scale,
                font,
                char_code,
                color,
            } => {
                let origin = self.at(*x, *y);
                let segments = self.glyph(font, *char_code, origin, *scale as f32 * SCALE)?;
                self.fill(segments, ink(color));
            }
            DisplayItem::Line {
                x,
                y,
                width,
                thickness,
                color,
                dashed,
            } => {
                let top = y - thickness / 2.;
                // As many dashes as fit, each followed by a gap of its size.
                let dash = thickness * 3.;
                let dashes = if *dashed && dash > 0. {
                    (width / dash / 2.).ceil().clamp(1., 2000.) as usize
                } else {
                    1
                };
                let length = if *dashed { dash.min(*width) } else { *width };
                for index in 0..dashes {
                    let x = x + index as f64 * dash * 2.;
                    self.fill(self.rect(x, top, length, *thickness), ink(color));
                }
            }
            DisplayItem::Rect {
                x,
                y,
                width,
                height,
                color,
            } => {
                // Behind the formula, so never in the colour of the text.
                self.shapes.push(Shape {
                    segments: self.rect(*x, *y, *width, *height),
                    color: Some(solid(color)),
                    line: None,
                });
            }
            DisplayItem::Path {
                x,
                y,
                commands,
                fill,
                color,
            } => {
                let segments = self.path(*x, *y, commands);
                // May turn the other way round, so it must not share a path.
                self.shapes.push(Shape {
                    segments,
                    color: ink(color),
                    line: (!fill).then_some(LINE * SCALE),
                });
            }
        }
        Ok(())
    }

    /// Glyphs and bars turn the same way, so they can share one path.
    fn fill(&mut self, segments: Vec<Segment>, color: Option<Color>) {
        match self.shapes.last_mut() {
            Some(last) if last.color == color && last.line.is_none() => {
                last.segments.extend(segments);
            }
            _ => self.shapes.push(Shape {
                segments,
                color,
                line: None,
            }),
        }
    }

    fn rect(&self, x: f64, y: f64, width: f64, height: f64) -> Vec<Segment> {
        vec![
            Segment::Move(self.at(x, y)),
            Segment::Line(self.at(x + width, y)),
            Segment::Line(self.at(x + width, y + height)),
            Segment::Line(self.at(x, y + height)),
            Segment::Close,
        ]
    }

    fn path(&self, x: f64, y: f64, commands: &[PathCommand]) -> Vec<Segment> {
        let at = |px: f64, py: f64| self.at(x + px, y + py);
        let mut path = Path::default();
        for command in commands {
            match *command {
                PathCommand::MoveTo { x, y } => path.line(Segment::Move, at(x, y)),
                PathCommand::LineTo { x, y } => path.line(Segment::Line, at(x, y)),
                PathCommand::QuadTo { x1, y1, x, y } => path.quad(at(x1, y1), at(x, y)),
                PathCommand::CubicTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                } => path.cubic(at(x1, y1), at(x2, y2), at(x, y)),
                PathCommand::Close => path.segments.push(Segment::Close),
            }
        }
        path.segments
    }

    fn glyph(&mut self, font: &str, code: u32, origin: Point, size: f32) -> Result<Vec<Segment>> {
        let missing = || {
            let c = char::from_u32(code).unwrap_or('\u{fffd}');
            format!("“{c}” cannot be used in formulas")
        };
        if !self.fonts.contains_key(font) {
            let file = ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{font}.ttf"));
            let Some(std::borrow::Cow::Borrowed(data)) = file else {
                return Err(anyhow!(missing()));
            };
            self.fonts.insert(font.to_owned(), Face::parse(data, 0)?);
        }
        let face = &self.fonts[font];
        let c = char::from_u32(code).with_context(missing)?;
        let glyph = face.glyph_index(c).with_context(missing)?;
        let mut outline = Outline {
            origin,
            scale: size / f32::from(face.units_per_em()),
            path: Path::default(),
        };
        // Spaces have no outline.
        face.outline_glyph(glyph, &mut outline);
        Ok(outline.path.segments)
    }
}

/// Black is what formulas have unless they set a colour themselves.
fn ink(color: &ratex_types::color::Color) -> Option<Color> {
    let color = solid(color);
    (color != Color::hex(0)).then_some(color)
}

fn solid(color: &ratex_types::color::Color) -> Color {
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u32;
    let rgb = channel(color.r) << 16 | channel(color.g) << 8 | channel(color.b);
    Color::hex(rgb).alpha(color.a.clamp(0., 1.))
}

#[derive(Default)]
struct Path {
    segments: Vec<Segment>,
    last: Point,
}

impl Path {
    fn line(&mut self, kind: fn(Point) -> Segment, to: Point) {
        self.segments.push(kind(to));
        self.last = to;
    }

    fn quad(&mut self, control: Point, to: Point) {
        let (a, b) = (self.last.lerp(control, 2. / 3.), to.lerp(control, 2. / 3.));
        self.cubic(a, b, to);
    }

    fn cubic(&mut self, a: Point, b: Point, to: Point) {
        self.segments.push(Segment::Cubic(a, b, to));
        self.last = to;
    }
}

/// Glyph outlines have their y axis pointing up.
struct Outline {
    origin: Point,
    scale: f32,
    path: Path,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> Point {
        self.origin.offset(x * self.scale, -y * self.scale)
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.line(Segment::Move, self.at(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line(Segment::Line, self.at(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad(self.at(x1, y1), self.at(x, y));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path
            .cubic(self.at(x1, y1), self.at(x2, y2), self.at(x, y));
    }

    fn close(&mut self) {
        self.path.segments.push(Segment::Close);
    }
}
