//! Word and PowerPoint files.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use cybermind_core::export::{Format, export};
use cybermind_core::*;

fn document() -> Document {
    let mut topic = TopicTree::new("Energy $E=mc^2$ & <mass>");
    let content = &mut topic.content;
    content.note = "**Bold** $x^2$ [site](https://a.b/?c&d)\n1. one\n  - two".into();
    content.start = Date::new(2026, 1, 5);
    content.labels = vec!["@Ana".into()];
    content.markers.task = Some(true);
    content.callouts = vec![Callout {
        title: "Look".into(),
        original: None,
    }];
    content.set_address("https://example.com/?a=1&b=2".into());
    let svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='20' height='10'><rect width='20' height='10'/></svg>";
    content.image = Some(Picture::new(svg.to_vec()).unwrap());
    topic.children = (0..14)
        .map(|n| TopicTree::new(format!("Child {n}\u{1}")).with([TopicTree::new("Deep")]))
        .collect();
    Document::from_sheet(Sheet::from_tree("S", TopicTree::new("Root").with([topic])))
}

fn files(format: Format) -> HashMap<String, Vec<u8>> {
    let bytes = export(&document(), 0, None, format).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut files = HashMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        files.insert(file.name().to_owned(), bytes);
    }
    files
}

fn resolve(folder: &str, target: &str) -> String {
    let mut path: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in target.split('/') {
        match part {
            ".." => drop(path.pop()),
            part => path.push(part),
        }
    }
    path.join("/")
}

/// What Office checks before it opens a file.
fn check(files: &HashMap<String, Vec<u8>>) {
    let types = String::from_utf8(files["[Content_Types].xml"].clone()).unwrap();
    for (name, bytes) in files {
        if !name.ends_with(".xml") && !name.ends_with(".rels") {
            continue;
        }
        let text = std::str::from_utf8(bytes).unwrap();
        let xml = roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        if name.ends_with(".xml") && name != "[Content_Types].xml" {
            assert!(
                types.contains(&format!("\"/{name}\"")),
                "{name} has no type"
            );
        }
        if let Some((folder, part)) = name.split_once("_rels/") {
            let mut ids = HashSet::new();
            for rel in xml.root_element().children() {
                ids.insert(rel.attribute("Id").unwrap().to_owned());
                if rel.attribute("TargetMode").is_none() {
                    let path = resolve(folder, rel.attribute("Target").unwrap());
                    assert!(files.contains_key(&path), "{name}: {path} is missing");
                }
            }
            let part = format!("{folder}{}", part.trim_end_matches(".rels"));
            let Some(part) = files.get(&part) else {
                continue;
            };
            let part = std::str::from_utf8(part).unwrap();
            let part = roxmltree::Document::parse(part).unwrap();
            for node in part.descendants() {
                for attribute in node.attributes() {
                    let is_reference = attribute
                        .namespace()
                        .is_some_and(|space| space.ends_with("officeDocument/2006/relationships"));
                    assert!(!is_reference || ids.contains(attribute.value()));
                }
            }
        }
    }
}

fn texts(xml: &[u8]) -> String {
    let xml = std::str::from_utf8(xml).unwrap();
    let xml = roxmltree::Document::parse(xml).unwrap();
    let texts = xml
        .descendants()
        .filter(|node| node.tag_name().name() == "t");
    texts
        .filter_map(|node| node.text())
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
fn word_documents_are_complete() {
    let files = files(Format::Word);
    check(&files);
    let text = texts(&files["word/document.xml"]);
    for part in [
        "Root",
        "☑ ",
        " & <mass>",
        "Look",
        "Bold",
        "site",
        "@Ana",
        "Child 13",
        "Deep",
    ] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
    // The map, the image and two formulas.
    assert_eq!(
        files.keys().filter(|name| name.contains("media/")).count(),
        4
    );
}

#[test]
fn presentations_are_complete() {
    let files = files(Format::PowerPoint);
    check(&files);
    let slides = files
        .keys()
        .filter(|name| name.starts_with("ppt/slides/slide"));
    // The map, 15 lines on 2 slides, 28 on 3, and one for every child.
    assert_eq!(slides.count(), 1 + 2 + 3 + 14);
    assert!(texts(&files["ppt/slides/slide4.xml"]).contains("Energy $E=mc^2$ & <mass> (1/3)"));
    assert!(texts(&files["ppt/notesSlides/notesSlide4.xml"]).contains("Bold"));
}
