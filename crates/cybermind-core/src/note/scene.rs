//! Notes as shapes, for the preview next to the map.

use unicode_segmentation::UnicodeSegmentation;

use super::parse::{Block, Kind, Span, parse};
use crate::color::Color;
use crate::font;
use crate::geometry::{Rect, pt};
use crate::math::{self, Formula, Piece};
use crate::scene::{Primitive, Stroke, TextRun, formula_shapes};

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub text: Color,
    pub link: Color,
}

/// A word or formula on its line.
struct Word<'a> {
    x: f32,
    width: f32,
    text: String,
    formula: Option<Formula>,
    span: &'a Span,
}

/// Lays the note out in a column of `width`, and returns its height.
pub fn layout(note: &str, width: f32, size: f32, colors: Colors) -> (Vec<Primitive>, f32) {
    let mut items = Vec::new();
    let mut top = 0.;
    for block in parse(note) {
        top = draw_block(&block, top, width, size, colors, &mut items);
    }
    (items, top)
}

fn draw_block(
    block: &Block,
    top: f32,
    width: f32,
    size: f32,
    colors: Colors,
    items: &mut Vec<Primitive>,
) -> f32 {
    let (indent, size, marker) = match block.kind {
        Kind::Heading(level) => (
            0.,
            size * [1.45, 1.25, 1.1][usize::from(level - 1).min(2)],
            None,
        ),
        Kind::Bullet(depth) => ((depth + 1) as f32 * size * 1.2, size, Some("•".to_owned())),
        Kind::Number(depth, number) => {
            let indent = (depth + 1) as f32 * size * 1.5;
            (indent, size, Some(format!("{number}.")))
        }
        Kind::Quote | Kind::Code => (size * 0.9, size, None),
        Kind::Paragraph => (0., size, None),
    };
    let bold = matches!(block.kind, Kind::Heading(_));
    let mut y = top + if bold { size * 0.3 } else { 0. };
    let start = y;
    for (index, line) in wrap(block, size, bold, width - indent).iter().enumerate() {
        let gap = size * 0.1;
        let formulas = || line.iter().filter_map(|word| word.formula.as_ref());
        let above = formulas().map(|f| f.ascent * size + gap);
        let below = formulas().map(|f| f.descent * size + gap);
        let baseline = y + above.fold(font::baseline(size), f32::max);
        let least = size * font::LINE_HEIGHT - font::baseline(size);
        let mut pen = Pen {
            size,
            bold,
            baseline,
            colors,
            items,
        };
        if let Some(marker) = marker.as_ref().filter(|_| index == 0) {
            let x = indent - size * 0.45 - font::width(marker, size, false);
            pen.text(marker, x, &Span::default());
        }
        for word in line {
            pen.word(word, indent);
        }
        y = baseline + below.fold(least, f32::max);
    }
    if block.kind == Kind::Quote {
        items.push(Primitive::Rect {
            rect: Rect::new(0., start, 2.5, y - start),
            radius: 1.,
            fill: Some(colors.text.alpha(0.3)),
            stroke: None,
        });
    }
    y + size * 0.25
}

struct Pen<'a> {
    size: f32,
    bold: bool,
    baseline: f32,
    colors: Colors,
    items: &'a mut Vec<Primitive>,
}

impl Pen<'_> {
    fn word(&mut self, word: &Word, indent: f32) {
        let x = indent + word.x;
        match &word.formula {
            Some(formula) => {
                let at = pt(x, self.baseline);
                let shapes = formula_shapes(formula, at, self.size, self.colors.text);
                self.items.extend(shapes);
            }
            None => self.text(&word.text, x, word.span),
        }
    }

    fn text(&mut self, text: &str, x: f32, span: &Span) {
        let (size, style) = (self.size, span.style);
        let bold = self.bold || style.bold;
        let width = font::width(text, size, bold);
        let color = if span.link.is_some() {
            self.colors.link
        } else {
            self.colors.text
        };
        if style.code {
            self.items.push(Primitive::Rect {
                rect: Rect::new(x, self.baseline - size, width, size * 1.3),
                radius: 2.,
                fill: Some(color.alpha(0.1)),
                stroke: None,
            });
        }
        if span.link.is_some() {
            let y = self.baseline + size * 0.16;
            self.items.push(Primitive::Path {
                segments: vec![
                    crate::scene::Segment::Move(pt(x, y)),
                    crate::scene::Segment::Line(pt(x + width, y)),
                ],
                fill: None,
                stroke: Stroke::solid(color.alpha(0.6), 1.),
            });
        }
        self.items.push(Primitive::Text(TextRun {
            at: pt(x, self.baseline),
            text: text.to_owned(),
            size,
            bold,
            italic: style.italic,
            strike: style.strike,
            color,
            width,
        }));
    }
}

fn wrap(block: &Block, size: f32, bold: bool, max: f32) -> Vec<Vec<Word<'_>>> {
    let mut lines = vec![Vec::new()];
    let mut x = 0.;
    for span in &block.spans {
        let formula = match math::pieces(&span.content)[..] {
            [Piece::Math(math)] if span.math => Formula::new(math).ok(),
            _ => None,
        };
        let words = match &formula {
            Some(_) => vec![span.content.as_str()],
            None => span.content.split_word_bounds().collect(),
        };
        for text in words {
            let width = match &formula {
                Some(formula) => formula.width * size,
                None => font::width(text, size, bold || span.style.bold),
            };
            let blank = text.trim().is_empty();
            if x > 0. && x + width > max && !blank {
                lines.push(Vec::new());
                x = 0.;
            }
            if x == 0. && blank && block.kind != Kind::Code {
                continue;
            }
            let line = lines.last_mut().expect("never empty");
            line.push(Word {
                x,
                width,
                text: text.to_owned(),
                formula: formula.clone(),
                span,
            });
            x += width;
        }
    }
    lines.into_iter().map(joined).collect()
}

/// Neighbouring words of a span as one, which needs fewer shapes.
fn joined(words: Vec<Word<'_>>) -> Vec<Word<'_>> {
    let mut line: Vec<Word> = Vec::new();
    for word in words {
        match line.last_mut() {
            Some(last) if last.formula.is_none() && std::ptr::eq(last.span, word.span) => {
                last.text.push_str(&word.text);
                last.width += word.width;
            }
            _ => line.push(word),
        }
    }
    line
}
