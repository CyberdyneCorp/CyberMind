use cybermind_core::export::{self, Format, export};
use cybermind_core::templates::TEMPLATES;
use cybermind_core::{import, *};

/// A map that uses every feature.
fn rich() -> Document {
    let mut task = TopicTree::new("Ship \"it\" <now> & #later");
    task.content.markers = Markers {
        priority: Some(2),
        progress: Some(4),
        flag: Some(Flag::Blue),
        star: true,
        task: Some(true),
        stickers: vec!["🚀".into()],
    };
    task.content.labels = vec!["urgent".into(), "q1".into()];
    let mut noted = TopicTree::new("Notes [here]");
    noted.content.note = "first line\nsecond, \"quoted\"".into();
    noted.content.set_address("https://example.com/a(b)".into());
    noted.content.style.fill = Some(Color::hex(0x336699));
    noted.content.style.shape = Some(Shape::Hexagon);
    let nested = TopicTree::new("Parent").with([
        TopicTree::new("Child").with([TopicTree::new("Grandchild")]),
        TopicTree::new("Ação 日本語"),
    ]);
    let mut sheet = Sheet::from_tree("Rich", TopicTree::new("Root").with([task, noted, nested]));
    let children = sheet.topic(sheet.root).children.clone();
    sheet.add_boundary(&children[0..2]);
    sheet.add_summary(&children[1..3], "In short").unwrap();
    sheet.relate(children[0], children[2]);
    sheet.relationships[0].title = "blocks".into();
    sheet.insert_floating((420., -260.), TopicTree::new("Floating"));
    sheet.structure = Structure::LogicRight;
    let mut second = Sheet::from_tree("Second", TopicTree::new("Another"));
    second.structure = Structure::OrgDown;
    Document {
        version: FORMAT_VERSION,
        sheets: vec![sheet, second],
        original: None,
    }
}

fn forget_originals(tree: &mut TopicTree) {
    tree.content.original = None;
    tree.boundaries.iter_mut().for_each(|b| b.original = None);
    tree.children.iter_mut().for_each(forget_originals);
    for summary in &mut tree.summaries {
        summary.original = None;
        forget_originals(&mut summary.content);
    }
}

fn text(format: Format) -> String {
    String::from_utf8(export(&rich(), 0, None, format).unwrap()).unwrap()
}

fn outline(document: &Document) -> String {
    export::plain_text(&document.sheets[0], document.sheets[0].root)
}

#[test]
fn every_format_exports_every_template_and_structure() {
    for template in &TEMPLATES {
        let mut document = template.document();
        document.sheets[0].validate().unwrap();
        for format in Format::ALL {
            // Images of all templates are covered by SVG; rasterising is slow.
            // The timeline needs dates and boards need tasks, which are tested
            // elsewhere.
            use Format::*;
            let slow = matches!(format, Png | Pdf | Word | PowerPoint | Timeline);
            if slow || format.is_board() || !format.fits(&document.sheets[0]) {
                continue;
            }
            let bytes = export(&document, 0, None, format).unwrap();
            assert!(!bytes.is_empty(), "{} {format:?}", template.name);
        }
        if document.sheets[0].is_diagram() {
            continue;
        }
        document.sheets[0].structure = Structure::Fishbone;
        assert!(export(&document, 0, None, Format::Svg).is_ok());
    }
}

#[test]
fn native_and_xmind_round_trip() {
    let document = rich();
    let native = export(&document, 0, None, Format::CyberMind).unwrap();
    assert_eq!(import::open("a.cybermind", &native).unwrap(), document);

    let archive = export(&document, 0, None, Format::XMind).unwrap();
    let back = import::open("a.xmind", &archive).unwrap();
    assert_eq!(back.sheets.len(), 2);
    let (old, new) = (&document.sheets[0], &back.sheets[0]);
    assert_eq!(new.structure, old.structure);
    assert_eq!(new.floating.len(), 1);
    assert_eq!(new.topic(new.floating[0]).position, Some((420., -260.)));
    let lines = |sheet: &Sheet| -> Vec<_> {
        let lines = sheet.relationships.iter();
        lines.map(|r| (r.from, r.to, r.title.clone())).collect()
    };
    assert_eq!(lines(new), lines(old));
    let mut expected = old.tree(old.root);
    // XMind has no emoji stickers.
    expected.children[0].content.markers.stickers.clear();
    let mut actual = new.tree(new.root);
    forget_originals(&mut actual);
    assert_eq!(actual, expected);
}

#[test]
fn markdown_round_trips_titles_notes_tasks_links_and_labels() {
    let mut document = rich();
    let sheet = &mut document.sheets[0];
    let floating = sheet.floating[0];
    sheet.remove(floating);
    sheet.relationships.clear();
    let markdown = export(&document, 0, None, Format::Markdown).unwrap();
    let back = import::open("rich.md", &markdown).unwrap();
    let (old, new) = (&document.sheets[0], &back.sheets[0]);
    // Emoji become part of the title, so compare the other branches exactly.
    let old_topics = old.topic(old.root).children.clone();
    let new_topics = new.topic(new.root).children.clone();
    let (a, b) = (old.content(old_topics[1]), new.content(new_topics[1]));
    assert_eq!((&a.title, &a.note), (&b.title, &b.note));
    assert_eq!(b.address(), "https://example.com/a%28b%29");
    assert_eq!(new.content(new_topics[0]).labels, ["urgent", "q1"]);
    assert_eq!(new.content(new_topics[0]).markers.priority, Some(2));
    let subtree = |sheet: &Sheet, id| export::plain_text(sheet, id);
    assert_eq!(subtree(old, old_topics[2]), subtree(new, new_topics[2]));
}

#[test]
fn markdown_reads_ordinary_documents() {
    let text = "# Title\n\nIntro text.\n\n## One\n- a\n  - [ ] b\n  - [x] c\n1. d\n\n## Two\n\n```\n# not a heading\n```\n";
    let document = import::open("doc.md", text.as_bytes()).unwrap();
    assert_eq!(
        outline(&document),
        "Title\n\tOne\n\t\ta\n\t\t\tb\n\t\t\tc\n\t\td\n\tTwo\n"
    );
    let sheet = &document.sheets[0];
    assert_eq!(sheet.content(sheet.root).note, "Intro text.");
}

#[test]
fn opml_freemind_text_and_mermaid_round_trip_the_outline() {
    let mut document = rich();
    let floating = document.sheets[0].floating[0];
    document.sheets[0].remove(floating);
    for (format, name) in [
        (Format::Opml, "a.opml"),
        (Format::FreeMind, "a.mm"),
        (Format::Text, "a.txt"),
    ] {
        let bytes = export(&document, 0, None, format).unwrap();
        let back = import::open(name, &bytes).unwrap();
        assert_eq!(outline(&back), outline(&document), "{format:?}");
    }
    let bytes = export(&document, 0, None, Format::MermaidMindmap).unwrap();
    let back = import::open("a.mmd", &bytes).unwrap();
    let marked = outline(&document).replace("Ship", "🚀 ☑ Ship");
    assert_eq!(outline(&back), marked);
}

#[test]
fn mermaid_escapes_what_would_break_the_diagram() {
    let mindmap = text(Format::MermaidMindmap);
    assert!(mindmap.starts_with("mindmap\n  n0((\"Root\"))\n"));
    assert!(mindmap.contains("Ship #quot;it#quot; #lt;now#gt; & #35;later"));
    let flowchart = text(Format::MermaidFlowchart);
    assert!(flowchart.starts_with("flowchart LR\n"));
    assert!(flowchart.contains("-.->|\"blocks\"|"));
}

/// Mermaid would take `%%{…}%%` out of the text and use it as settings.
#[test]
fn titles_cannot_change_the_settings_of_mermaid() {
    let title = "a %%{init: {'theme': 'dark'}}%% b";
    let map = Document::from_sheet(Sheet::from_tree("x", TopicTree::new(title)));
    let mut sheet = Sheet::new_diagram("x", diagram::Kind::Flowchart);
    sheet.append(sheet.root, TopicTree::new(title));
    let chart = Document::from_sheet(sheet);
    for (document, format) in [
        (&map, Format::MermaidMindmap),
        (&map, Format::MermaidFlowchart),
        (&chart, Format::MermaidFlowchart),
    ] {
        let text = export(document, 0, None, format).unwrap();
        assert!(
            !String::from_utf8_lossy(&text).contains("%%{"),
            "{format:?}"
        );
        let back = import::open("a.mmd", &text).unwrap();
        let mut topics = back.sheets[0].topics.values();
        assert!(
            topics.any(|topic| topic.content.title == title),
            "{format:?}"
        );
    }
}

#[test]
fn html_never_contains_active_content_from_the_map() {
    let mut topic = TopicTree::new("<script>alert(1)</script>");
    topic.content.set_address("javascript:alert(1)".into());
    topic.content.note = "<img src=x onerror=alert(1)>".into();
    let document = Document::from_sheet(Sheet::from_tree("x", TopicTree::new("r").with([topic])));
    let html = export(&document, 0, None, Format::Html).unwrap();
    let html = String::from_utf8(html).unwrap();
    for bad in ["<script", "javascript:", "<img"] {
        assert!(!html.contains(bad), "{bad}");
    }
}

#[test]
fn csv_quotes_fields_and_defuses_formulas() {
    let sheet = Sheet::from_tree(
        "x",
        TopicTree::new("=1+1").with([TopicTree::new("a, \"b\"")]),
    );
    let csv = export::csv(&sheet, sheet.root);
    assert!(csv.contains(",'=1+1,"));
    assert!(csv.contains(",\"a, \"\"b\"\"\","));
}

#[test]
fn svg_is_valid_xml_with_all_titles() {
    let svg = text(Format::Svg);
    let document = roxmltree::Document::parse(&svg).unwrap();
    let texts: Vec<_> = document.descendants().filter_map(|n| n.text()).collect();
    for title in [
        "Root",
        "In short",
        "Floating",
        "blocks",
        "Ship \"it\" <now> & #later",
    ] {
        assert!(texts.contains(&title), "{title}");
    }
}

#[test]
fn png_and_pdf_are_written() {
    let png = export(&rich(), 0, None, Format::Png).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let pdf = export(&rich(), 0, None, Format::Pdf).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

#[test]
fn focus_limits_the_export_to_a_branch() {
    let document = rich();
    let sheet = &document.sheets[0];
    let parent = sheet.topic(sheet.root).children[2];
    let bytes = export(&document, 0, Some(parent), Format::Text).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text, "Parent\n\tChild\n\t\tGrandchild\n\tAção 日本語\n");
}

#[test]
fn unreadable_files_are_errors_not_panics() {
    for (name, bytes) in [
        ("a.xmind", &b"not a zip"[..]),
        ("a.cybermind", b"{}"),
        ("a.opml", b"<opml>"),
        ("a.mm", b"<map/>"),
        ("a.mmd", b"sequenceDiagram\n a->>b: Hi"),
        ("a.exe", b"MZ"),
        ("a.txt", b"\xff\xfe\x00"),
    ] {
        assert!(import::open(name, bytes).is_err(), "{name}");
    }
    let deep: String = "<outline text=\"x\">".repeat(100_000);
    assert!(import::open("a.opml", format!("<opml><body>{deep}").as_bytes()).is_err());
    // Odd but legal: endless indentation is clamped.
    let nested: String = (0..1000).map(|i| format!("{}x\n", " ".repeat(i))).collect();
    assert!(import::open("a.txt", nested.as_bytes()).is_ok());
}

#[test]
fn markdown_emphasis_inside_a_title_becomes_plain_text() {
    let source = "# Map\n- Press **Tab** or **Enter**\n- 2 ** 3\n- a \\*\\*b\\*\\*\n";
    let document = import::open("a.md", source.as_bytes()).unwrap();
    let sheet = &document.sheets[0];
    let titles = sheet.topic(sheet.root).children.iter();
    let titles: Vec<_> = titles.map(|id| sheet.content(*id).title.as_str()).collect();
    assert_eq!(titles, ["Press Tab or Enter", "2 ** 3", "a **b**"]);
}

#[test]
fn png_background_covers_every_edge() {
    for template in &cybermind_core::templates::TEMPLATES {
        let png = export(&template.document(), 0, None, Format::Png).unwrap();
        let image = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        let (right, bottom) = (image.width() - 1, image.height() - 1);
        for (x, y) in [(0, 0), (right, 0), (0, bottom), (right, bottom)] {
            let pixel = image.pixel(x, y).unwrap();
            assert_eq!(pixel.alpha(), 255, "{} at {x},{y}", template.name);
        }
    }
}

#[test]
fn markdown_keeps_dates_people_callouts_and_lists_in_notes() {
    let mut topic = TopicTree::new("Task");
    let content = &mut topic.content;
    content.start = Date::new(2026, 1, 5);
    content.due = Date::new(2026, 1, 9);
    content.labels = vec!["@Ana Lima".into()];
    content.markers.priority = Some(2);
    content.callouts = vec![Callout {
        title: "Careful".into(),
        original: None,
    }];
    content.note = "Steps:\n- a\n  - *b*\n\nDone $x$".into();
    let sheet = Sheet::from_tree("S", TopicTree::new("Root").with([topic.clone()]));
    let markdown = cybermind_core::export::markdown(&sheet, sheet.root);
    let back = import::markdown(&markdown, "");
    assert_eq!(back.children[0].content, topic.content, "{markdown}");
}

#[test]
fn facts_at_the_end_of_a_line_come_in_any_order() {
    let all = ["`@Ana`", "(P2)", "(due 2026-01-09)", "`x`"];
    for turn in 0..all.len() {
        let mut facts = all;
        facts.rotate_left(turn);
        let tree = import::markdown(&format!("- Task {}", facts.join(" ")), "");
        let content = &tree.content;
        assert_eq!(content.title, "Task");
        assert_eq!(content.due, Date::new(2026, 1, 9));
        assert_eq!(
            (content.markers.priority, content.labels.len()),
            (Some(2), 2)
        );
    }
    // Only one of each; the first stays in the title.
    let tree = import::markdown("- Task (P1) (P2)", "");
    assert_eq!(tree.content.title, "Task (P1)");
}
