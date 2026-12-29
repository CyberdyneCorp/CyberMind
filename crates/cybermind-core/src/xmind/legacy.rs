//! XMind 8 and older: `content.xml`, translated to the JSON of today.

use std::collections::HashMap;

use anyhow::{Context, Result, ensure};
use roxmltree::Node;
use serde_json::{Value, json};

use super::{FILE_LINK, Object, put_list};
use crate::blob::Blob;
use crate::import::MAX_DEPTH;

/// Attached files have a new folder in today's format.
pub(super) fn moved_file((name, data): (String, Blob)) -> (String, Blob) {
    (moved(&name), data)
}

fn moved(name: &str) -> String {
    match name.strip_prefix("attachments/") {
        Some(file) => format!("resources/{file}"),
        None => name.to_owned(),
    }
}

/// `lost` receives the kinds of content that have no translation.
pub(super) fn sheets(
    content: &str,
    styles: &str,
    lost: &mut Vec<&'static str>,
) -> Result<Vec<Value>> {
    let document = roxmltree::Document::parse(content).context("content.xml is damaged")?;
    let styles = roxmltree::Document::parse(styles).ok();
    let styles = styles.as_ref().map(read_styles).unwrap_or_default();
    let mut reader = Reader { styles, lost };
    let sheets = children(document.root_element(), "sheet");
    sheets.map(|sheet| reader.sheet(sheet)).collect()
}

fn children<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> + use<'a, 'i> {
    node.children().filter(move |c| c.tag_name().name() == name)
}

/// The entries of a list such as `<labels><label/><label/></labels>`.
fn entries<'a, 'i>(
    node: Node<'a, 'i>,
    list: &'static str,
    entry: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> + use<'a, 'i> {
    children(node, list).flat_map(move |list| children(list, entry))
}

fn child_text(node: Node, name: &'static str) -> String {
    let child = children(node, name).next();
    child.and_then(|n| n.text()).unwrap_or_default().to_owned()
}

/// Attributes such as `xlink:href`, whatever prefix the file uses.
fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    let attribute = node.attributes().find(|a| a.name() == name);
    attribute.map(|a| a.value())
}

/// Style properties by style id, under their JSON names.
fn read_styles(document: &roxmltree::Document) -> HashMap<String, Object> {
    let nodes = document.descendants();
    let styles = nodes.filter(|node| node.tag_name().name() == "style");
    let read = |style: Node| {
        let id = style.attribute("id")?.to_owned();
        let properties = style.children().filter(Node::is_element);
        let attributes = properties.flat_map(|p| p.attributes());
        let named = attributes.map(|a| {
            let prefix = match a.namespace() {
                Some(uri) if uri.contains("svg") => "svg:",
                Some(uri) if uri.contains("Format") => "fo:",
                _ => "",
            };
            (format!("{prefix}{}", a.name()), a.value().into())
        });
        Some((id, named.collect()))
    };
    styles.filter_map(read).collect()
}

struct Reader<'a> {
    styles: HashMap<String, Object>,
    lost: &'a mut Vec<&'static str>,
}

impl Reader<'_> {
    fn sheet(&mut self, node: Node) -> Result<Value> {
        let root = children(node, "topic").next();
        let root = root.context("a sheet has no root topic")?;
        let lines = entries(node, "relationships", "relationship").map(|line| {
            let mut json = self.part(line, "title");
            json.insert("end1Id".to_owned(), line.attribute("end1").into());
            json.insert("end2Id".to_owned(), line.attribute("end2").into());
            json.into()
        });
        let lines: Vec<Value> = lines.collect();
        Ok(json!({
            "id": node.attribute("id"),
            "title": child_text(node, "title"),
            "relationships": lines,
            "rootTopic": self.topic(root, 1)?,
        }))
    }

    /// Id, title and style, which most elements have.
    fn part(&self, node: Node, title: &'static str) -> Object {
        let mut json = Object::new();
        let id = node.attribute("id").unwrap_or_default();
        json.insert("id".to_owned(), id.into());
        json.insert("title".to_owned(), child_text(node, title).into());
        let style = node.attribute("style-id");
        if let Some(properties) = style.and_then(|id| self.styles.get(id)) {
            let style = json!({ "id": style, "properties": properties });
            json.insert("style".to_owned(), style);
        }
        json
    }

    fn topic(&mut self, node: Node, depth: usize) -> Result<Object> {
        ensure!(depth < MAX_DEPTH, "the map is nested too deeply");
        let mut json = self.part(node, "title");
        for (key, name) in [("branch", "branch"), ("structureClass", "structure-class")] {
            if let Some(value) = node.attribute(name) {
                json.insert(key.to_owned(), value.into());
            }
        }
        if let Some(link) = attribute(node, "href") {
            json.insert("href".to_owned(), moved_link(link).into());
        }
        let note = children(node, "notes").map(|notes| child_text(notes, "plain"));
        let note = note.collect::<String>().trim().to_owned();
        if !note.is_empty() {
            json.insert("notes".to_owned(), json!({ "plain": { "content": note } }));
        }
        let labels = entries(node, "labels", "label");
        let labels = labels.filter_map(|label| Some(label.text()?.into()));
        put_list(&mut json, "labels", labels.collect());
        let markers = entries(node, "marker-refs", "marker-ref");
        let markers = markers.map(|m| json!({ "markerId": m.attribute("marker-id") }));
        put_list(&mut json, "markers", markers.collect());
        if let Some(image) = children(node, "img").next() {
            json.insert("image".to_owned(), read_image(image));
        }
        if let Some(position) = children(node, "position").next() {
            let axis = |name| attribute(position, name)?.parse::<f64>().ok();
            let position = json!({ "x": axis("x"), "y": axis("y") });
            json.insert("position".to_owned(), position);
        }
        let boundaries = entries(node, "boundaries", "boundary");
        let boundaries = boundaries.map(|b| self.span(b).into());
        put_list(&mut json, "boundaries", boundaries.collect());
        let summaries = entries(node, "summaries", "summary").map(|summary| {
            let mut json = self.span(summary);
            json.insert("topicId".to_owned(), summary.attribute("topic-id").into());
            json.into()
        });
        put_list(&mut json, "summaries", summaries.collect());
        let extensions = entries(node, "extensions", "extension");
        self.lost.extend(extensions.map(lost_extension));
        self.subtopics(node, &mut json, depth)?;
        Ok(json)
    }

    fn span(&self, node: Node) -> Object {
        let mut json = self.part(node, "title");
        json.insert("range".to_owned(), node.attribute("range").into());
        json
    }

    fn subtopics(&mut self, node: Node, json: &mut Object, depth: usize) -> Result<()> {
        let mut groups = Object::new();
        for group in entries(node, "children", "topics") {
            let mut topics = Vec::new();
            for topic in children(group, "topic") {
                topics.push(self.topic(topic, depth + 1)?.into());
            }
            put_list(
                &mut groups,
                group.attribute("type").unwrap_or("attached"),
                topics,
            );
        }
        if !groups.is_empty() {
            json.insert("children".to_owned(), groups.into());
        }
        Ok(())
    }
}

fn moved_link(link: &str) -> String {
    match link.strip_prefix(FILE_LINK) {
        Some(name) => format!("{FILE_LINK}{}", moved(name)),
        None => link.to_owned(),
    }
}

fn read_image(node: Node) -> Value {
    let side = |name| attribute(node, name)?.parse::<f64>().ok();
    json!({
        "src": moved_link(attribute(node, "src").unwrap_or_default()),
        "width": side("width"),
        "height": side("height"),
        "align": attribute(node, "align").unwrap_or("top"),
    })
}

fn lost_extension(extension: Node) -> &'static str {
    let provider = extension.attribute("provider").unwrap_or_default();
    if provider.contains("audio") {
        "Audio notes"
    } else if provider.contains("task") {
        "Task details, such as dates"
    } else {
        "Other XMind content"
    }
}
