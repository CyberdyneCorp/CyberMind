//! XMind files have to survive a visit to CyberMind, whatever is in them.

use std::io::{Cursor, Read, Write};

use cybermind_core::export::{Format, export};
use cybermind_core::xmind::{Report, hidden_in};
use cybermind_core::{import, *};
use serde_json::{Value, json};

fn png(side: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let picture = image::RgbaImage::from_pixel(side, side / 2, image::Rgba([200, 40, 90, 255]));
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn unzipped(archive: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut bytes = Vec::new();
    zip.by_name(name).ok()?.read_to_end(&mut bytes).unwrap();
    Some(bytes)
}

/// The way XMind writes them, with things CyberMind has no idea of.
fn sheets() -> Value {
    json!([{
        "id": "sheet", "class": "sheet", "title": "Map",
        "theme": { "id": "theme", "map": { "id": "m", "properties": { "svg:fill": "#ffffff" } } },
        "relationships": [
            { "id": "odd", "end1Id": "frame", "end2Id": "b" },
            { "id": "line", "end1Id": "a", "end2Id": "b", "controlPoints": { "0": { "x": 1, "y": 2 } } },
        ],
        "rootTopic": {
            "id": "root", "class": "topic", "title": "Root",
            "structureClass": "org.xmind.ui.map.clockwise",
            "children": {
                "attached": [
                    {
                        "id": "a", "title": "Rich title",
                        "attributedTitle": [{ "text": "Rich ", "fo:color": "#ff0000" }, { "text": "title" }],
                        "notes": {
                            "plain": { "content": "bold note\n" },
                            "realHTML": { "content": "<div><strong>bold</strong> note</div>" },
                        },
                        "markers": [{ "markerId": "star-red" }, { "markerId": "smiley-smile" }],
                        "style": { "id": "st", "properties": {
                            "svg:fill": "#ff000080", "fill-pattern": "crossing",
                            "shape-class": "org.xmind.topicShape.circle",
                        } },
                        "image": { "src": "xap:resources/photo.png", "align": "left" },
                        "customWidth": 220,
                    },
                    {
                        "id": "b", "title": "report.pdf", "href": "xap:resources/report.pdf",
                        "extensions": [
                            { "provider": "org.xmind.ui.task", "content": { "status": "todo", "due": 5 } },
                            { "provider": "org.xmind.ui.mathJax", "content": { "content": "\\unknown" } },
                        ],
                        "children": { "callout": [{ "id": "c", "title": "Note this" }] },
                    },
                    { "id": "d", "title": "Jump", "href": "xmind:#a" },
                ],
                "detached": [{ "id": "f", "title": "Free", "position": { "x": 400.0, "y": -90.0 } }],
            },
            "boundaries": [{ "id": "frame", "range": "master", "style": { "id": "x" } }],
        },
    }])
}

fn archive() -> Vec<u8> {
    let photo = png(64);
    zipped(&[
        ("content.json", sheets().to_string().as_bytes()),
        ("metadata.json", br#"{"dataStructureVersion":"2"}"#),
        ("resources/photo.png", &photo),
        ("resources/report.pdf", b"%PDF of someone"),
        ("resources/unused.png", b"nobody refers to this"),
    ])
}

fn opened() -> (Document, Report) {
    import::open_with_report("map.xmind", &archive()).unwrap()
}

fn exported(document: &Document) -> (Vec<u8>, Value) {
    let bytes = export(document, 0, None, Format::XMind).unwrap();
    let content = unzipped(&bytes, "content.json").unwrap();
    let sheets = serde_json::from_slice(&content).unwrap();
    (bytes, sheets)
}

fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut all = sheet.all().into_iter();
    all.find(|id| sheet.content(*id).title == title).unwrap()
}

fn attached(sheets: &Value, index: usize) -> &Value {
    &sheets[0]["rootTopic"]["children"]["attached"][index]
}

#[test]
fn an_unchanged_map_is_written_back_exactly() {
    let (document, _) = opened();
    // Also after the map was saved as a CyberMind file in between.
    let saved = document.to_json().unwrap();
    for document in [&document, &Document::from_json(&saved).unwrap()] {
        let (bytes, sheets_now) = exported(document);
        assert_eq!(sheets_now, sheets());
        let photo = unzipped(&bytes, "resources/photo.png");
        assert_eq!(photo, Some(png(64)));
        let report = unzipped(&bytes, "resources/report.pdf");
        assert_eq!(report.as_deref(), Some(&b"%PDF of someone"[..]));
        assert_eq!(unzipped(&bytes, "resources/unused.png"), None);
        let metadata = unzipped(&bytes, "metadata.json").unwrap();
        let metadata: Value = serde_json::from_slice(&metadata).unwrap();
        assert_eq!(metadata["dataStructureVersion"], "2");
    }
}

#[test]
fn only_what_the_user_changed_is_different() {
    let (mut document, _) = opened();
    let sheet = &mut document.sheets[0];
    let (a, b) = (find(sheet, "Rich title"), find(sheet, "report.pdf"));
    sheet.edit(a, |topic| {
        topic.title = "Plain".into();
        topic.style.bold = Some(true);
        topic.markers.priority = Some(1);
        topic.image.as_mut().unwrap().scale(0.5);
    });
    sheet.edit(b, |topic| topic.markers.task = Some(true));
    let (_, now) = exported(&document);

    let mut expected = attached(&sheets(), 0).clone();
    expected["title"] = "Plain".into();
    expected.as_object_mut().unwrap().remove("attributedTitle");
    expected["style"]["properties"]["fo:font-weight"] = "bold".into();
    let markers = expected["markers"].as_array_mut().unwrap();
    markers.push(json!({ "markerId": "priority-1" }));
    expected["image"]["width"] = 32.0.into();
    expected["image"]["height"] = 16.0.into();
    assert_eq!(attached(&now, 0), &expected);

    let mut expected = attached(&sheets(), 1).clone();
    expected["extensions"][0]["content"]["status"] = "done".into();
    let mut actual = attached(&now, 1).clone();
    // The order of extensions has no meaning.
    let extensions = actual["extensions"].as_array_mut().unwrap();
    extensions.rotate_right(1);
    assert_eq!(actual, expected);
}

#[test]
fn removing_things_removes_them_from_the_file() {
    let (mut document, _) = opened();
    let sheet = &mut document.sheets[0];
    let (a, b) = (find(sheet, "Rich title"), find(sheet, "report.pdf"));
    sheet.edit(a, |topic| {
        topic.image = None;
        topic.note.clear();
        topic.markers.star = false;
    });
    sheet.remove(b);
    let (bytes, now) = exported(&document);
    let topic = attached(&now, 0);
    assert_eq!(topic.get("image"), None);
    assert_eq!(topic.get("notes"), None);
    assert_eq!(topic["markers"], json!([{ "markerId": "smiley-smile" }]));
    assert_eq!(now[0].get("relationships"), None);
    for file in ["resources/photo.png", "resources/report.pdf"] {
        assert_eq!(unzipped(&bytes, file), None, "{file}");
    }
}

#[test]
fn copies_get_their_own_ids_and_share_files() {
    let (mut document, _) = opened();
    let sheet = &mut document.sheets[0];
    let tree = sheet.tree(sheet.root);
    sheet.append(sheet.root, tree);
    document.sheets.push(document.sheets[0].clone());
    let (_, now) = exported(&document);
    let mut ids = Vec::new();
    collect_ids(&now, &mut ids);
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), count);
    let back = import::open("b.xmind", &exported(&document).0).unwrap();
    assert_eq!(back.sheets[1].topics.len(), document.sheets[1].topics.len());
}

/// Ids of sheets, topics, boundaries and lines; styles have their own.
fn collect_ids(value: &Value, ids: &mut Vec<String>) {
    match value {
        Value::Array(list) => list.iter().for_each(|v| collect_ids(v, ids)),
        Value::Object(object) => {
            ids.extend(object.get("id").and_then(Value::as_str).map(str::to_owned));
            let parts = object
                .iter()
                .filter(|(key, _)| !matches!(key.as_str(), "style" | "theme"));
            parts.for_each(|(_, v)| collect_ids(v, ids));
        }
        _ => {}
    }
}

#[test]
fn files_with_the_same_name_from_two_maps_do_not_mix() {
    let (mut document, _) = opened();
    let mut other = opened().0;
    let id = find(&other.sheets[0], "Rich title");
    other.sheets[0].edit(id, |topic| {
        topic.image.as_mut().unwrap().data = png(32).into();
    });
    let pasted = other.sheets[0].tree(id);
    let root = document.sheets[0].root;
    document.sheets[0].append(root, pasted);
    let back = import::open("b.xmind", &exported(&document).0).unwrap();
    let topics = back.sheets[0].topics.values();
    let images = topics.filter_map(|topic| topic.content.image.as_ref());
    let sizes: Vec<_> = images.map(|image| image.data.len()).collect();
    assert_eq!(sizes, [png(64).len(), png(32).len()]);
}

#[test]
fn the_report_names_what_is_not_shown() {
    let (document, report) = opened();
    let kinds: Vec<_> = report.hidden.keys().copied().collect();
    assert_eq!(
        kinds,
        [
            "Equations",
            "Other markers",
            "Task details, such as dependencies",
            "Title formatting",
        ]
    );
    assert!(report.lost.is_empty());
    let sheet = &document.sheets[0];
    assert!(hidden_in(sheet.content(sheet.root)).is_empty());
    let plain = import::open_with_report("a.md", b"# A\n- b").unwrap().1;
    assert!(plain.is_empty());
}

#[test]
fn an_image_that_cannot_be_shown_is_reported_and_kept() {
    let mut content = sheets();
    content[0]["rootTopic"]["children"]["attached"][0]["image"]["src"] =
        "xap:resources/x.heic".into();
    let bytes = zipped(&[
        ("content.json", content.to_string().as_bytes()),
        ("resources/x.heic", b"not a known format"),
    ]);
    let (document, report) = import::open_with_report("a.xmind", &bytes).unwrap();
    assert_eq!(report.hidden["Images in other formats"], 1);
    let (bytes, now) = exported(&document);
    assert_eq!(now, content);
    assert!(unzipped(&bytes, "resources/x.heic").is_some());
}

#[test]
fn hostile_files_cannot_break_the_writer() {
    // Every place holds the wrong kind of value.
    let odd = json!([{
        "id": 7, "title": [], "relationships": {},
        "rootTopic": {
            "id": null, "title": 5, "children": [1], "markers": {}, "extensions": [3],
            "style": "x", "notes": 1, "image": [], "boundaries": [null], "summaries": "s",
        },
    }]);
    let bytes = zipped(&[("content.json", odd.to_string().as_bytes())]);
    let mut document = import::open("a.xmind", &bytes).unwrap();
    let sheet = &mut document.sheets[0];
    let root = sheet.root;
    sheet.edit(root, |topic| {
        topic.style.bold = Some(true);
        topic.markers.task = Some(true);
        topic.image = Some(Picture::new(png(8)).unwrap());
    });
    let child = sheet.append(root, TopicTree::new("child"));
    sheet.add_boundary(&[child]);
    sheet.insert_floating((1., 2.), TopicTree::new("free"));
    let back = import::open("b.xmind", &exported(&document).0).unwrap();
    assert_eq!(back.sheets[0].topics.len(), 3);

    // A path in a saved map must not escape the folder it is unpacked to.
    let json = document.to_json().unwrap();
    let json = json.replace(
        "\"image\": {",
        "\"image\": { \"source\": \"xap:../../evil\",",
    );
    let document = Document::from_json(&json).unwrap();
    let (bytes, _) = exported(&document);
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert!(zip.file_names().all(|name| !name.contains("..")));
}

#[test]
fn reads_xmind_8_files() {
    let content = r#"<?xml version="1.0"?><xmap-content xmlns="urn:xmind:xmap:xmlns:content:2.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:xhtml="http://www.w3.org/1999/xhtml" xmlns:svg="http://www.w3.org/2000/svg">
      <sheet id="s"><title>Old</title><topic id="r" structure-class="org.xmind.ui.org-chart.down"><title>Root</title>
      <children>
        <topics type="attached">
          <topic id="a" xlink:href="https://x.org" style-id="red"><title>A</title>
            <xhtml:img xhtml:src="xap:attachments/p.png" svg:width="40" svg:height="20"/>
            <marker-refs><marker-ref marker-id="priority-1"/></marker-refs><labels><label>L</label></labels>
            <extensions><extension provider="org.xmind.ui.taskInfo"/></extensions></topic>
          <topic id="b"><title>B</title></topic>
        </topics>
        <topics type="detached"><topic id="f"><title>F</title><position svg:x="300" svg:y="-50"/></topic></topics>
        <topics type="summary"><topic id="z"><title>Sum</title></topic></topics>
      </children>
      <boundaries><boundary id="bo" range="(0,1)"><title>Frame</title></boundary></boundaries>
      <summaries><summary id="su" range="(0,1)" topic-id="z"/></summaries>
      </topic><relationships><relationship id="l" end1="a" end2="f"><title>why</title></relationship></relationships></sheet></xmap-content>"#;
    let styles = r##"<xmap-styles xmlns="urn:xmind:xmap:xmlns:style:2.0" xmlns:svg="http://www.w3.org/2000/svg" xmlns:fo="http://www.w3.org/1999/XSL/Format"><styles>
      <style id="red" type="topic"><topic-properties svg:fill="#FF0000" fo:font-style="italic" shape-class="org.xmind.topicShape.rect"/></style></styles></xmap-styles>"##;
    let bytes = zipped(&[
        ("content.xml", content.as_bytes()),
        ("styles.xml", styles.as_bytes()),
        ("attachments/p.png", &png(16)),
    ]);
    let (document, report) = import::open_with_report("old.xmind", &bytes).unwrap();
    let sheet = &document.sheets[0];
    assert_eq!(sheet.structure, Structure::OrgDown);
    let child = sheet.content(find(sheet, "A"));
    assert_eq!(child.address(), "https://x.org");
    assert_eq!(child.markers.priority, Some(1));
    assert_eq!(child.labels, ["L"]);
    assert_eq!(child.style.fill, Some(Color::hex(0xff0000)));
    assert_eq!(child.style.shape, Some(Shape::Rectangle));
    assert!(child.style.italic);
    let image = child.image.as_ref().unwrap();
    assert_eq!((image.width, image.height), (40., 20.));
    let root = sheet.topic(sheet.root);
    assert_eq!(root.boundaries[0].title, "Frame");
    assert_eq!(sheet.content(root.summaries[0].topic).title, "Sum");
    assert_eq!(sheet.topic(sheet.floating[0]).position, Some((300., -50.)));
    assert_eq!(sheet.relationships[0].title, "why");
    assert_eq!(report.lost["Task details, such as dates"], 1);
    // Written in the format of today, with the image.
    let back = import::open("new.xmind", &exported(&document).0).unwrap();
    let sheet = &back.sheets[0];
    assert!(sheet.content(find(sheet, "A")).image.is_some());
}

#[test]
fn links_files_callouts_and_notes_are_shown() {
    let (document, _) = opened();
    let sheet = &document.sheets[0];
    let (a, b, d) = (
        find(sheet, "Rich title"),
        find(sheet, "report.pdf"),
        find(sheet, "Jump"),
    );
    assert_eq!(sheet.content(a).note, "**bold** note");
    assert_eq!(sheet.content(b).callouts[0].title, "Note this");
    assert_eq!(sheet.content(d).linked_topic(), Some(a));
    let Some(Target::File(file)) = &sheet.content(b).link else {
        panic!("no file");
    };
    assert_eq!(
        (file.name.as_str(), &file.data[..]),
        ("report.pdf", &b"%PDF of someone"[..])
    );
}

#[test]
fn new_links_files_callouts_notes_and_dates_are_written() {
    let mut sheet = Sheet::from_tree("S", TopicTree::new("Root"));
    let [a, b] = ["A", "B"].map(|title| sheet.append(sheet.root, TopicTree::new(title)));
    sheet.link_topics(a, b);
    sheet.edit(a, |topic| {
        topic.note = "# Plan\n- **one** $x^2$\n  1. two & <three>\n\nend".into();
        topic.callouts.push(Callout {
            title: "Look".into(),
            original: None,
        });
        topic.start = Date::new(2026, 2, 27);
        topic.due = Date::new(2026, 3, 2);
        topic.labels = vec!["@Ana".into(), "x".into()];
    });
    let file = Attachment::new("/home/me/plan.txt", b"text".to_vec()).unwrap();
    sheet.edit(b, |topic| topic.link = Some(Target::File(file)));
    let (bytes, now) = exported(&Document::from_sheet(sheet.clone()));
    assert_eq!(unzipped(&bytes, "resources/plan.txt").unwrap(), b"text");
    let html = attached(&now, 0)["notes"]["realHTML"]["content"]
        .as_str()
        .unwrap();
    assert!(html.starts_with("<h1>Plan</h1><ul><li><strong>one</strong> $x^2$<ol><li>two &amp;"));
    let back = import::open("b.xmind", &bytes).unwrap();
    for (id, was) in sheet.topics.iter() {
        let mut is = back.sheets[0].content(*id).clone();
        // Only the origin may differ.
        is.original = None;
        is.callouts.iter_mut().for_each(|c| c.original = None);
        if let Some(Target::File(file)) = &mut is.link {
            assert_eq!(std::mem::take(&mut file.source), "xap:resources/plan.txt");
        }
        assert_eq!(is, was.content);
    }
}

#[test]
fn changing_a_task_keeps_what_else_it_says() {
    let mut content = sheets();
    let topics = &mut content[0]["rootTopic"]["children"]["attached"];
    topics[0].as_object_mut().unwrap().remove("image");
    let topic = &mut topics[1];
    topic["extensions"][0]["content"] = json!({
        "status": "todo", "startDate": "2026-01-05T09:00:00Z", "dueDate": 1767830400000i64,
        "assignees": [{ "name": "Ana", "id": 1 }, { "name": "Bo", "id": 2 }], "dependencies": [7],
    });
    let bytes = zipped(&[("content.json", content.to_string().as_bytes())]);
    let mut document = import::open("a.xmind", &bytes).unwrap();
    assert_eq!(exported(&document).1, content);
    let sheet = &mut document.sheets[0];
    let id = find(sheet, "report.pdf");
    assert_eq!(sheet.content(id).labels, ["@Ana", "@Bo"]);
    assert_eq!(sheet.content(id).due, Date::new(2026, 1, 8));
    sheet.edit(id, |topic| {
        topic.labels = vec!["@Bo".into(), "@Cy".into()];
        topic.due = Date::new(2026, 1, 9);
    });
    let now = exported(&document).1;
    let topic = attached(&now, 1);
    let extensions = topic["extensions"].as_array().unwrap();
    let task = extensions
        .iter()
        .find(|e| e["provider"] == "org.xmind.ui.task")
        .unwrap();
    assert_eq!(
        task["content"],
        json!({
            "status": "todo", "startDate": "2026-01-05T09:00:00Z", "dueDate": "2026-01-09T00:00:00.000Z",
            "assignees": [{ "name": "Bo", "id": 2 }], "dependencies": [7],
        })
    );
    assert_eq!(topic["labels"], json!(["@Cy"]));
}

#[test]
fn themes_travel_to_xmind_and_back() {
    for theme in &theme::THEMES {
        let mut sheet = Sheet::from_tree("S", TopicTree::new("Root"));
        sheet.theme = theme.id.to_string();
        let (bytes, _) = exported(&Document::from_sheet(sheet));
        let mut back = import::open("b.xmind", &bytes).unwrap();
        let is = back.sheets[0].look().clone();
        assert_eq!((is.background, is.text), (theme.background, theme.text));
        assert_eq!(
            (is.root, &is.branches),
            (theme.root, &theme.branches),
            "{}",
            theme.id
        );
        assert_eq!((is.line, is.tapered), (theme.line, theme.tapered));
        for (is, was) in is.levels.iter().zip(&theme.levels) {
            assert_eq!(
                (is.shape, is.font_size, is.bold),
                (was.shape, was.font_size, was.bold)
            );
        }
        // Changing it again replaces the old one.
        back.sheets[0].own_theme = None;
        back.sheets[0].theme = "candy".into();
        let (bytes, _) = exported(&back);
        let again = import::open("b.xmind", &bytes).unwrap();
        let candy = Theme::by_id("candy");
        assert_eq!(again.sheets[0].look().background, candy.background);
    }
}
