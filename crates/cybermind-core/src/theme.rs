//! Map themes: colours, line style and how each level of topic is drawn.

use std::borrow::Cow;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::model::Shape;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineStyle {
    Curve,
    Elbow,
    Straight,
}

/// How a topic uses its branch colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Paint {
    /// Solid branch colour.
    Filled,
    /// Branch colour blended into the background.
    Tinted,
    /// Background with a branch coloured outline.
    Outlined,
    /// Text only.
    Bare,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub shape: Shape,
    pub paint: Paint,
    pub font_size: f32,
    pub bold: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub id: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub background: Color,
    pub text: Color,
    pub root: Color,
    /// Main branches cycle through these.
    pub branches: Cow<'static, [Color]>,
    pub line: LineStyle,
    pub line_width: f32,
    /// Connectors start thick at the root and get thinner.
    pub tapered: bool,
    /// Root, main topics, everything deeper.
    pub levels: [Level; 3],
}

impl LineStyle {
    pub const ALL: [LineStyle; 3] = [LineStyle::Curve, LineStyle::Elbow, LineStyle::Straight];

    pub fn name(self) -> &'static str {
        match self {
            LineStyle::Curve => "Curved",
            LineStyle::Elbow => "Elbow",
            LineStyle::Straight => "Straight",
        }
    }
}

impl Paint {
    pub const ALL: [Paint; 4] = [Paint::Filled, Paint::Tinted, Paint::Outlined, Paint::Bare];

    pub fn name(self) -> &'static str {
        match self {
            Paint::Filled => "Filled",
            Paint::Tinted => "Tinted",
            Paint::Outlined => "Outlined",
            Paint::Bare => "Text only",
        }
    }
}

impl Theme {
    /// Most colours a theme can have for its branches.
    pub const MAX_BRANCHES: usize = 12;

    /// A theme for the user to change, beginning as this one.
    pub fn customized(&self) -> Theme {
        Theme {
            id: Cow::Borrowed("own"),
            name: Cow::Borrowed("My theme"),
            ..self.clone()
        }
    }

    /// Themes in files can say anything.
    pub fn validate(&self) -> Result<()> {
        let count = self.branches.len();
        ensure!(
            (1..=Self::MAX_BRANCHES).contains(&count),
            "a theme needs 1 to {} branch colours",
            Self::MAX_BRANCHES
        );
        let sizes = self.levels.iter().map(|level| level.font_size);
        ensure!(
            (0.5..=12.).contains(&self.line_width)
                && sizes.into_iter().all(|size| (8. ..=96.).contains(&size)),
            "the theme has an unusable size"
        );
        Ok(())
    }

    pub fn is_dark(&self) -> bool {
        self.background.luminance() < 0.2
    }

    pub fn level(&self, depth: usize) -> &Level {
        &self.levels[depth.min(2)]
    }

    /// The theme with this id, or the default one.
    pub fn by_id(id: &str) -> &'static Theme {
        THEMES
            .iter()
            .find(|theme| theme.id == id)
            .unwrap_or(&THEMES[0])
    }
}

pub(crate) const fn level(shape: Shape, paint: Paint, font_size: f32, bold: bool) -> Level {
    Level {
        shape,
        paint,
        font_size,
        bold,
    }
}

pub(crate) const fn c(rgb: u32) -> Color {
    Color::hex(rgb)
}

pub static THEMES: [Theme; 10] = [
    Theme {
        id: Cow::Borrowed("aurora"),
        name: Cow::Borrowed("Aurora"),
        background: c(0xfbfbfd),
        text: c(0x23262f),
        root: c(0x2b2f77),
        branches: Cow::Borrowed(&[
            c(0x5b5bd6),
            c(0x0d9b8a),
            c(0xe5702a),
            c(0xd6409f),
            c(0x2f7fe0),
            c(0x5f9a2f),
        ]),
        line: LineStyle::Curve,
        line_width: 2.2,
        tapered: true,
        levels: [
            level(Shape::Rounded, Paint::Filled, 24., true),
            level(Shape::Rounded, Paint::Filled, 16., true),
            level(Shape::Rounded, Paint::Tinted, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("midnight"),
        name: Cow::Borrowed("Midnight"),
        background: c(0x14161f),
        text: c(0xe4e6ee),
        root: c(0x7c7cf5),
        branches: Cow::Borrowed(&[
            c(0x7aa2f7),
            c(0x7fd1ae),
            c(0xf6b26b),
            c(0xf28fad),
            c(0xbb9af7),
            c(0x7dcfff),
        ]),
        line: LineStyle::Curve,
        line_width: 2.2,
        tapered: true,
        levels: [
            level(Shape::Rounded, Paint::Filled, 24., true),
            level(Shape::Rounded, Paint::Filled, 16., true),
            level(Shape::Rounded, Paint::Tinted, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("neon"),
        name: Cow::Borrowed("Cyber Neon"),
        background: c(0x0a0b14),
        text: c(0xdbe7ff),
        root: c(0x00e5ff),
        branches: Cow::Borrowed(&[
            c(0x00e5ff),
            c(0xff2fb9),
            c(0xa6ff3d),
            c(0xffb52e),
            c(0x9b6bff),
        ]),
        line: LineStyle::Elbow,
        line_width: 1.8,
        tapered: false,
        levels: [
            level(Shape::Hexagon, Paint::Outlined, 24., true),
            level(Shape::Rectangle, Paint::Outlined, 16., true),
            level(Shape::Rectangle, Paint::Bare, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("paper"),
        name: Cow::Borrowed("Paper"),
        background: c(0xf7f3ea),
        text: c(0x3a332a),
        root: c(0x3a332a),
        branches: Cow::Borrowed(&[
            c(0x9c4a34),
            c(0x4f6f52),
            c(0xb07d2b),
            c(0x3f5f7f),
            c(0x7a4f7a),
        ]),
        line: LineStyle::Curve,
        line_width: 1.8,
        tapered: false,
        levels: [
            level(Shape::Rounded, Paint::Outlined, 24., true),
            level(Shape::Underline, Paint::Bare, 16., true),
            level(Shape::Underline, Paint::Bare, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("mono"),
        name: Cow::Borrowed("Monochrome"),
        background: c(0xffffff),
        text: c(0x18181b),
        root: c(0x18181b),
        branches: Cow::Borrowed(&[c(0x3f3f46)]),
        line: LineStyle::Elbow,
        line_width: 1.6,
        tapered: false,
        levels: [
            level(Shape::Rectangle, Paint::Filled, 22., true),
            level(Shape::Rectangle, Paint::Outlined, 15., true),
            level(Shape::Rectangle, Paint::Bare, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("ocean"),
        name: Cow::Borrowed("Ocean"),
        background: c(0xf1f8fb),
        text: c(0x12344a),
        root: c(0x0b4f6c),
        branches: Cow::Borrowed(&[
            c(0x01789f),
            c(0x20947f),
            c(0x3a6ea5),
            c(0x5a8f29),
            c(0x6a5acd),
        ]),
        line: LineStyle::Curve,
        line_width: 2.4,
        tapered: true,
        levels: [
            level(Shape::Pill, Paint::Filled, 24., true),
            level(Shape::Pill, Paint::Filled, 16., true),
            level(Shape::Pill, Paint::Tinted, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("sunset"),
        name: Cow::Borrowed("Sunset"),
        background: c(0xfff8f3),
        text: c(0x43261c),
        root: c(0xb8324f),
        branches: Cow::Borrowed(&[
            c(0xd9533b),
            c(0xd9822b),
            c(0xc2417c),
            c(0x8b4fae),
            c(0xb08900),
        ]),
        line: LineStyle::Curve,
        line_width: 2.4,
        tapered: true,
        levels: [
            level(Shape::Ellipse, Paint::Filled, 24., true),
            level(Shape::Pill, Paint::Filled, 16., true),
            level(Shape::Underline, Paint::Bare, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("forest"),
        name: Cow::Borrowed("Forest"),
        background: c(0x16201b),
        text: c(0xe3ecdf),
        root: c(0x9ac58a),
        branches: Cow::Borrowed(&[
            c(0x9ac58a),
            c(0xe0b567),
            c(0x7fb7a8),
            c(0xd08c60),
            c(0xb5c46a),
        ]),
        line: LineStyle::Curve,
        line_width: 2.2,
        tapered: true,
        levels: [
            level(Shape::Rounded, Paint::Filled, 24., true),
            level(Shape::Rounded, Paint::Tinted, 16., true),
            level(Shape::Underline, Paint::Bare, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("blueprint"),
        name: Cow::Borrowed("Blueprint"),
        background: c(0x123a63),
        text: c(0xeaf4ff),
        root: c(0xffffff),
        branches: Cow::Borrowed(&[c(0xbfe0ff), c(0xffe08a), c(0xa8f0d1)]),
        line: LineStyle::Straight,
        line_width: 1.6,
        tapered: false,
        levels: [
            level(Shape::Rectangle, Paint::Outlined, 24., true),
            level(Shape::Rectangle, Paint::Outlined, 16., true),
            level(Shape::Plain, Paint::Bare, 14., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("candy"),
        name: Cow::Borrowed("Candy"),
        background: c(0xfffafd),
        text: c(0x41304a),
        root: c(0x8d4fd6),
        branches: Cow::Borrowed(&[
            c(0xef6aa0),
            c(0x4fb3e8),
            c(0xf2a33a),
            c(0x52b788),
            c(0x9d7bea),
        ]),
        line: LineStyle::Curve,
        line_width: 3.,
        tapered: true,
        levels: [
            level(Shape::Pill, Paint::Filled, 26., true),
            level(Shape::Rounded, Paint::Tinted, 17., true),
            level(Shape::Pill, Paint::Tinted, 14., false),
        ],
    },
];
