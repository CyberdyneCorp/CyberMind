//! The look of a whole sheet: background, branch colours, and how each level
//! of topics is drawn.

use std::borrow::Cow;

use serde_json::{Value, json};

use super::{Object, SHAPES, object};
use crate::color::Color;
use crate::model::Shape;
use crate::theme::{Level, LineStyle, Paint, Theme};

const LEVELS: [&str; 3] = ["centralTopic", "mainTopic", "subTopic"];
const LINES: [(&str, LineStyle); 9] = [
    ("curve", LineStyle::Curve),
    ("roundedElbow", LineStyle::Elbow),
    ("straight", LineStyle::Straight),
    ("bight", LineStyle::Curve),
    ("elbow", LineStyle::Elbow),
    ("fold", LineStyle::Elbow),
    ("roundedfold", LineStyle::Elbow),
    ("sinus", LineStyle::Curve),
    ("arrowedCurve", LineStyle::Curve),
];
const LINE: &str = "org.xmind.branchConnection.";

/// The properties of one section of a theme.
struct Section<'a>(&'a Value);

impl Section<'_> {
    fn text(&self, name: &str) -> &str {
        self.0["properties"][name]
            .as_str()
            .unwrap_or_default()
            .trim()
    }

    /// `None` also for `none`, `inherited` and colours nobody can see.
    fn color(&self, name: &str) -> Option<Color> {
        let color: Color = self.text(name).parse().ok()?;
        (color.a > 0).then_some(color)
    }

    fn size(&self, name: &str) -> Option<f32> {
        let text = self.text(name).trim_end_matches(char::is_alphabetic);
        text.parse().ok().filter(|size: &f32| size.is_finite())
    }
}

/// The theme of a sheet as far as it can be shown.
pub fn read(sheet: &Object) -> Option<Theme> {
    let theme = sheet.get("theme")?;
    let map = Section(&theme["map"]);
    let background = map.color("svg:fill")?;
    let [central, main, sub] = LEVELS.map(|level| Section(&theme[level]));
    let ink = if background.luminance() < 0.2 {
        0xf0f1f5
    } else {
        0x1f222b
    };
    let line = central.color("line-color");
    let root = central.color("svg:fill").or(line);
    let root = root.unwrap_or(Color::hex(ink));
    let colors = map.text("multi-line-colors").split_whitespace();
    let mut branches: Vec<Color> = colors.filter_map(|color| color.parse().ok()).collect();
    branches.truncate(Theme::MAX_BRANCHES);
    if branches.is_empty() {
        branches.push(line.or(main.color("svg:fill")).unwrap_or(root));
    }
    let class = central.text("line-class");
    let class = class.strip_prefix(LINE).unwrap_or(class);
    let style = LINES.iter().find(|(name, _)| *name == class);
    let width = central.size("line-width").unwrap_or(2.);
    Some(Theme {
        id: Cow::Borrowed("xmind"),
        name: Cow::Borrowed("From XMind"),
        background,
        text: sub.color("fo:color").unwrap_or(Color::hex(ink)),
        root,
        branches: branches.into(),
        line: style.map_or(LineStyle::Curve, |(_, style)| *style),
        line_width: width.clamp(1., 8.),
        tapered: map.text("line-tapered") == "tapered",
        levels: [
            level(&central, 0, 28.),
            level(&main, 1, 18.),
            level(&sub, 2, 14.),
        ],
    })
}

fn level(section: &Section, depth: usize, size: f32) -> Level {
    let shape = SHAPES
        .iter()
        .find(|(class, _)| *class == section.text("shape-class"));
    let shape = shape.map_or(SHAPES[0].1, |(_, shape)| *shape);
    let empty = section.text("fill-pattern") == "none"
        || section.text("svg:fill") == "none"
        || section
            .text("svg:fill")
            .parse()
            .is_ok_and(|c: Color| c.a == 0);
    let paint = match (empty, depth) {
        (true, _) if section.size("border-line-width").is_some_and(|w| w > 0.) => Paint::Outlined,
        (true, _) => Paint::Bare,
        (false, 2) => Paint::Tinted,
        (false, _) => Paint::Filled,
    };
    // XMind has no name for topics that are only text.
    let shape = match (paint, shape) {
        (Paint::Bare, Shape::Rounded) => Shape::Plain,
        (_, shape) => shape,
    };
    let weight = section.size("fo:font-weight").unwrap_or(400.);
    Level {
        shape,
        paint,
        font_size: section.size("fo:font-size").unwrap_or(size).clamp(8., 72.),
        bold: weight >= 600. || section.text("fo:font-weight") == "bold",
    }
}

/// Changes the theme in the file to `theme`. Everything that is not known
/// here, such as fonts, stays.
pub fn write(sheet: &mut Object, theme: &Theme, new_id: impl FnMut() -> String) {
    let mut new_id = new_id;
    let mut json = object(sheet.remove("theme").unwrap_or_default());
    // They name built-in themes, which this no longer is.
    json.remove("skeletonThemeId");
    json.remove("colorThemeId");
    let mut set = |section: &str, values: Vec<(&str, String)>| {
        let section = json.entry(section).or_insert_with(|| json!({}));
        // Files can contain anything.
        if !section.is_object() {
            *section = json!({});
        }
        if !section["properties"].is_object() {
            section["properties"] = json!({});
        }
        if section["id"].as_str().is_none() {
            section["id"] = new_id().into();
        }
        for (name, value) in values {
            section["properties"][name] = value.into();
        }
    };
    let colors: Vec<String> = theme.branches.iter().map(Color::to_string).collect();
    let colors = colors.join(" ");
    let tapered = if theme.tapered { "tapered" } else { "none" };
    set(
        "map",
        vec![
            ("svg:fill", theme.background.to_string()),
            ("multi-line-colors", colors.clone()),
            ("color-list", format!("{} {colors}", theme.background)),
            ("line-tapered", tapered.to_owned()),
        ],
    );
    let line = LINES.iter().find(|(_, style)| *style == theme.line);
    let line = format!("{LINE}{}", line.map_or("curve", |(name, _)| name));
    let shape_class = |level: &Level| {
        let shape = SHAPES.iter().find(|(_, shape)| *shape == level.shape);
        shape.map_or(SHAPES[0].0, |(class, _)| *class).to_owned()
    };
    for (depth, (section, level)) in LEVELS.into_iter().zip(&theme.levels).enumerate() {
        let filled = matches!(level.paint, Paint::Filled | Paint::Tinted);
        let fill = match (filled, depth) {
            (false, _) => "none".to_owned(),
            (true, 0) => theme.root.to_string(),
            (true, _) => "inherited".to_owned(),
        };
        let border = if level.paint == Paint::Outlined {
            "2pt"
        } else {
            "0pt"
        };
        let text = match level.paint {
            // XMind picks black or white by itself.
            Paint::Filled => "inherited".to_owned(),
            _ => theme.text.to_string(),
        };
        let mut values = vec![
            ("shape-class", shape_class(level)),
            ("svg:fill", fill),
            (
                "fill-pattern",
                if filled { "solid" } else { "none" }.to_owned(),
            ),
            ("border-line-width", border.to_owned()),
            ("fo:color", text),
            ("fo:font-size", format!("{}pt", level.font_size)),
            (
                "fo:font-weight",
                if level.bold { "600" } else { "400" }.to_owned(),
            ),
            ("line-class", line.clone()),
        ];
        if depth == 0 {
            values.push(("line-width", format!("{}pt", theme.line_width)));
            values.push(("line-color", theme.root.to_string()));
            values.push(("border-line-color", theme.root.to_string()));
        }
        set(section, values);
    }
    sheet.insert("theme".to_owned(), json.into());
}
