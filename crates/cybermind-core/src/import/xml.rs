use anyhow::{Context, Result, ensure};
use roxmltree::{Document, Node};

use super::MAX_DEPTH;
use crate::model::{Content, TopicTree};

pub fn opml(text: &str) -> Result<TopicTree> {
    let document = Document::parse(text).context("the OPML file is damaged")?;
    let find = |name: &str| document.descendants().find(|n| n.has_tag_name(name));
    let body = find("body").context("the OPML file has no body")?;
    let mut topics = Vec::new();
    for outline in elements(body, "outline") {
        topics.push(opml_topic(outline, 1)?);
    }
    if topics.len() == 1 {
        return Ok(topics.remove(0));
    }
    let title = find("title").and_then(|n| n.text()).unwrap_or("Outline");
    Ok(TopicTree::new(title).with(topics))
}

fn elements<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> + use<'a, 'i> {
    node.children()
        .filter(move |child| child.has_tag_name(name))
}

fn opml_topic(node: Node, depth: usize) -> Result<TopicTree> {
    ensure!(depth < MAX_DEPTH, "the outline is nested too deeply");
    let attribute = |name: &str| node.attribute(name).unwrap_or_default().to_owned();
    let mut content = Content::titled(
        node.attribute("text")
            .or(node.attribute("title"))
            .unwrap_or_default(),
    );
    content.note = attribute("_note");
    let address = node.attribute("url").or(node.attribute("htmlUrl"));
    content.set_address(address.unwrap_or_default().to_owned());
    content.markers.task = match node.attribute("_status") {
        Some("checked") => Some(true),
        Some("unchecked") => Some(false),
        _ => None,
    };
    let children: Result<Vec<_>> = elements(node, "outline")
        .map(|child| opml_topic(child, depth + 1))
        .collect();
    Ok(TopicTree {
        content,
        children: children?,
        ..Default::default()
    })
}

pub fn freemind(text: &str) -> Result<TopicTree> {
    let document = Document::parse(text).context("the FreeMind file is damaged")?;
    let root = elements(document.root_element(), "node")
        .next()
        .context("the FreeMind file has no topics")?;
    freemind_topic(root, 1)
}

fn freemind_topic(node: Node, depth: usize) -> Result<TopicTree> {
    ensure!(depth < MAX_DEPTH, "the map is nested too deeply");
    let mut content = Content::titled(node.attribute("TEXT").unwrap_or_default());
    content.set_address(node.attribute("LINK").unwrap_or_default().to_owned());
    content.collapsed = node.attribute("FOLDED") == Some("true");
    let color = |name: &str| node.attribute(name).and_then(|c| c.parse().ok());
    content.style.text = color("COLOR");
    content.style.fill = color("BACKGROUND_COLOR");
    for rich in elements(node, "richcontent") {
        match rich.attribute("TYPE") {
            Some("NOTE") => content.note = rich_text(rich),
            Some("NODE") => content.title = rich_text(rich),
            _ => {}
        }
    }
    for icon in elements(node, "icon") {
        match icon.attribute("BUILTIN").unwrap_or_default() {
            "button_ok" | "checked" => content.markers.task = Some(true),
            "unchecked" => content.markers.task = Some(false),
            "bookmark" => content.markers.star = true,
            name => {
                let priority = name.strip_prefix("full-").and_then(|n| n.parse().ok());
                if let Some(priority @ 1..=7) = priority {
                    content.markers.priority = Some(priority);
                }
            }
        }
    }
    let children: Result<Vec<_>> = elements(node, "node")
        .map(|child| freemind_topic(child, depth + 1))
        .collect();
    let children = children?;
    content.collapsed &= !children.is_empty();
    Ok(TopicTree {
        content,
        children,
        ..Default::default()
    })
}

/// Text of an embedded HTML body, one line per paragraph.
fn rich_text(node: Node) -> String {
    let paragraphs: Vec<String> = node
        .descendants()
        .filter(|n| n.has_tag_name("p") || n.has_tag_name("li"))
        .map(all_text)
        .collect();
    if paragraphs.is_empty() {
        return all_text(node);
    }
    paragraphs.join("\n").trim().to_owned()
}

fn all_text(node: Node) -> String {
    let text: String = node
        .descendants()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
