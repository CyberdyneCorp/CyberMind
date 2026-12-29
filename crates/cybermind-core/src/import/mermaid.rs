use anyhow::{Result, ensure};

use super::OutlineBuilder;
use super::text::indentation;
use crate::model::{Shape, TopicTree};

/// Mermaid `mindmap` diagrams, with or without a surrounding code fence.
pub fn mermaid(text: &str) -> Result<TopicTree> {
    let mut lines = text.lines().filter(|line| {
        let line = line.trim();
        !line.is_empty() && !line.starts_with("```") && !line.starts_with("%%")
    });
    let header = lines.next().map(str::trim);
    ensure!(
        header == Some("mindmap"),
        "only Mermaid mindmap diagrams can be imported"
    );
    let mut outline = OutlineBuilder::new();
    for line in lines {
        let trimmed = line.trim();
        // Icon and class annotations belong to the previous node.
        if trimmed.starts_with("::") {
            continue;
        }
        outline.push(indentation(line), node(trimmed));
    }
    Ok(outline.finish("Mind map"))
}

fn node(text: &str) -> TopicTree {
    const SHAPES: [(&str, &str, Option<Shape>); 7] = [
        ("((", "))", Some(Shape::Ellipse)),
        ("{{", "}}", Some(Shape::Hexagon)),
        ("))", "((", None),
        (")", "(", None),
        ("([", "])", Some(Shape::Pill)),
        ("[", "]", Some(Shape::Rectangle)),
        ("(", ")", Some(Shape::Rounded)),
    ];
    // An id may come before the shape, so look for the earliest opening.
    let opening = text.find(['(', '[', '{', ')']);
    if let Some(at) = opening
        && !text[..at].contains(' ')
    {
        for (open, close, shape) in SHAPES {
            let inner = text[at..]
                .strip_prefix(open)
                .and_then(|rest| rest.strip_suffix(close));
            if let Some(inner) = inner {
                let mut topic = TopicTree::new(decode(inner));
                // Shapes our exporter uses by default carry no information.
                topic.content.style.shape =
                    shape.filter(|shape| matches!(shape, Shape::Hexagon | Shape::Pill));
                return topic;
            }
        }
    }
    TopicTree::new(decode(text))
}

fn decode(text: &str) -> String {
    let text = text.trim();
    let text = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text);
    let text = text.trim_matches('`');
    [
        ("<br/>", "\n"),
        ("<br>", "\n"),
        ("#quot;", "\""),
        ("#lt;", "<"),
        ("#gt;", ">"),
        ("#96;", "`"),
        ("#35;", "#"),
    ]
    .iter()
    .fold(text.to_owned(), |text, (code, plain)| {
        text.replace(code, plain)
    })
    .trim()
    .to_owned()
}
