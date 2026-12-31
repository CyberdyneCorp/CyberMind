//! What the tests share.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use cybermind_core::diagram::{Access, Key, Kind, Row, Scope};
use cybermind_core::templates::TEMPLATES;
use cybermind_core::*;
use cybermind_sync::{Digest, Files, Shared};

/// Files that several people reach.
#[derive(Clone, Default)]
pub struct Store(pub Rc<RefCell<HashMap<Digest, Blob>>>);

impl Files for Store {
    fn put(&mut self, digest: Digest, contents: &Blob) {
        self.0.borrow_mut().insert(digest, contents.clone());
    }

    fn get(&self, digest: Digest) -> Option<Blob> {
        self.0.borrow().get(&digest).cloned()
    }
}

/// Several people with the same document.
pub fn people<const COUNT: usize>(document: &Document) -> [Shared; COUNT] {
    let files = Store::default();
    let first = Shared::new_with(document, Box::new(files.clone()), 1).unwrap();
    let state = first.state();
    let mut first = Some(first);
    std::array::from_fn(|index| {
        first.take().unwrap_or_else(|| {
            let seed = 100 + index as u64;
            Shared::open_with(&state, Box::new(files.clone()), seed).unwrap()
        })
    })
}

/// Changes the first sheet and returns the update.
pub fn edit<R>(person: &mut Shared, edit: impl FnOnce(&mut Sheet) -> R) -> (R, Vec<u8>) {
    let changed = person.change(|document| edit(&mut document.sheets[0]));
    let (result, update) = changed.unwrap();
    (result, update.expect("nothing changed"))
}

/// Gives everyone everything, and checks that all have the same.
pub fn meet(people: &mut [Shared]) {
    let states: Vec<Vec<u8>> = people.iter().map(Shared::state).collect();
    for person in people.iter_mut() {
        for state in &states {
            person.receive(state).unwrap();
        }
    }
    for person in &people[1..] {
        assert_eq!(person.document(), people[0].document());
    }
}

pub fn sheet(person: &Shared) -> &Sheet {
    &person.document().sheets[0]
}

pub fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut all = sheet.topics.values();
    let found = all.find(|topic| topic.content.title == title);
    found.unwrap_or_else(|| panic!("no {title}")).id
}

pub fn has(sheet: &Sheet, title: &str) -> bool {
    let mut all = sheet.topics.values();
    all.any(|topic| topic.content.title == title)
}

pub fn titles(sheet: &Sheet, parent: &str) -> Vec<String> {
    let children = sheet.topic(find(sheet, parent)).children.iter();
    children.map(|c| sheet.content(*c).title.clone()).collect()
}

/// `root` with `a`, `b` and `c`, each with two subtopics such as `a1`.
pub fn map() -> Document {
    let branch = |name: &str| {
        let below = [1, 2].map(|number| TopicTree::new(format!("{name}{number}")));
        TopicTree::new(name).with(below)
    };
    let root = TopicTree::new("root").with(["a", "b", "c"].map(branch));
    Document::from_sheet(Sheet::from_tree("Map", root))
}

pub fn picture(byte: u8) -> Picture {
    Picture {
        data: vec![byte; 100].into(),
        width: 40.5,
        height: 30.,
        source: "resources/a.png".into(),
    }
}

pub fn original(name: &str) -> Option<Arc<Original>> {
    let json = serde_json::json!({ "class": name, "size": 1.5, "list": [1, null, {"a": "b"}] });
    let files = BTreeMap::from([(format!("{name}.mp3"), vec![7_u8; 50].into())]);
    let json = json.as_object().unwrap().clone();
    Some(Arc::new(Original { json, files }))
}

/// Every field has a value. The compiler asks for new ones.
pub fn full_content(linked: TopicId) -> Content {
    Content {
        title: "Full \"title\"\nin two lines".into(),
        note: "# A note\n\n- with a list 🚀\n".into(),
        link: Some(Target::Topic { topic: linked }),
        callouts: vec![
            Callout {
                title: "Look".into(),
                original: original("callout"),
            },
            Callout {
                title: "Look".into(),
                original: None,
            },
        ],
        start: Date::new(2026, 1, 31),
        due: Date::new(2026, 2, 28),
        labels: vec!["@ann".into(), "red".into(), "red".into()],
        image: Some(picture(1)),
        stereotype: "interface".into(),
        rows: vec![
            Row {
                name: "id".into(),
                kind: "int".into(),
                comment: "the id".into(),
                keys: vec![Key::Primary, Key::Foreign],
                access: Some(Access::Private),
                scope: Some(Scope::Static),
            },
            Row::default(),
        ],
        // Only steps of sequences have one.
        part: None,
        markers: Markers {
            priority: Some(1),
            progress: Some(3),
            flag: Some(Flag::Green),
            star: true,
            task: Some(false),
            stickers: vec!["🎉".into(), "🍀".into()],
        },
        style: TopicStyle {
            shape: Some(Shape::Hexagon),
            fill: Some(Color::hex(0x123456)),
            text: Some(Color::hex(0xffffff).alpha(0.5)),
            branch: Some(Color::hex(0xff0000)),
            font_size: Some(17.3),
            bold: Some(false),
            italic: true,
            strike: true,
            size: Some((120.1, 80.7)),
        },
        structure: Some(Structure::Fishbone),
        collapsed: true,
        original: original("topic"),
    }
}

/// A map in which everything that a map can have is there.
pub fn full_map() -> Sheet {
    let mut sheet = map().sheets.remove(0);
    let [a, b, c, a1] = ["a", "b", "c", "a1"].map(|title| find(&sheet, title));
    let end = sheet.add_summary(&[a, b], "sum").unwrap();
    sheet.add_summary(&[c], "sum of c").unwrap();
    sheet.append(end, TopicTree::new("below the summary"));
    sheet.add_boundary(&[b, c]);
    sheet.add_boundary(&[b, c]);
    sheet.add_boundary(&[a1]);
    let floating = sheet.insert_floating((-300.5, 0.1), TopicTree::new("floating"));
    sheet.insert_floating((9., 9.), map().sheets[0].tree(TopicId(1)));
    sheet.relate(a, floating);
    sheet.relate(floating, end);
    let root = sheet.root;
    let topic = sheet.topic_mut(root).unwrap();
    topic.boundaries[0].title = "Frame".into();
    topic.boundaries[1].original = original("frame");
    topic.summaries[0].original = original("summary");
    sheet.edit(b, |content| *content = full_content(floating));
    sheet.move_beside_parent(a1, Some((-120.5, 33.)));
    let links = [
        Target::Address("https://example.org/?a=\"b\"".into()),
        Target::Sheet { sheet: 77 },
        Target::File(Attachment {
            name: "list.csv".into(),
            data: vec![9; 32].into(),
            source: "xap:attachments/list.csv".into(),
        }),
    ];
    for (topic, link) in ["a2", "b1", "b2"].into_iter().zip(links) {
        let id = find(&sheet, topic);
        sheet.edit(id, |content| content.link = Some(link));
    }
    let line = &mut sheet.relationships[0];
    *line = Relationship {
        from: line.from,
        to: line.to,
        title: "because".into(),
        style: Connector::REMARK,
        start: "0..*".into(),
        end: "1".into(),
        bend: Some((12.5, -40.)),
        original: original("line"),
    };
    sheet.structure = Structure::OrgDown;
    sheet.theme = "ocean".into();
    let mut theme = Theme::by_id("neon").customized();
    theme.line_width = 3.3;
    sheet.own_theme = Some(Arc::new(theme));
    sheet.original = original("sheet");
    sheet.validate().unwrap();
    sheet
}

/// Every kind of step.
pub const SEQUENCE: &str = "sequenceDiagram
  autonumber
  actor A
  participant B
  participant C
  A->>B: ask
  activate B
  alt yes
    loop often
      B->>C: work
      activate C
      C--xB: lost
    end
    deactivate C
  else no
    C-)B: later
  end
  par one
    B->>B: think
  and two
    Note left of C: aside
  end
  opt maybe
    break never
      Note over A,C: all
    end
  end
  B-->>A: answer
  deactivate B
  Note right of A: end
";

/// A diagram of each kind. The compiler asks for new kinds.
pub fn full_diagram(kind: Kind) -> Sheet {
    let template = |name: &str| {
        let template = TEMPLATES.iter().find(|template| template.name == name);
        template.unwrap().document().sheets.remove(0)
    };
    let mut sheet = match kind {
        Kind::Flowchart => template("Swimlanes"),
        Kind::ConceptMap => map().sheets[0].concept_map(),
        Kind::State | Kind::Entity | Kind::Class | Kind::Sequence => {
            let chart = match kind {
                Kind::State => "stateDiagram-v2\n[*] --> A\nstate A {\n B --> C : go\n}\nA --> [*]",
                Kind::Entity => "erDiagram\nA ||--o{ B : has\nA {\n int id PK \"the id\"\n}",
                Kind::Sequence => SEQUENCE,
                _ => {
                    "classDiagram\nclass A {\n +pay(sum) bool\n -int x\n}\nA \"1\" <|-- \"*\" B : is"
                }
            };
            let mut sheet = Sheet::new_diagram("Diagram", kind);
            mermaid::Chart::read(chart).unwrap().apply(&mut sheet);
            sheet
        }
    };
    assert_eq!(sheet.diagram.unwrap().kind, kind);
    sheet.diagram.as_mut().unwrap().direction = Direction::Left;
    let shapes = sheet.shapes();
    let last = *shapes.last().unwrap();
    sheet.edit(last, |content| {
        *content = Content {
            part: content.part,
            ..full_content(shapes[0])
        }
    });
    sheet.topic_mut(last).unwrap().position = Some((-20.25, 1e5));
    if let Some(line) = sheet.relationships.first_mut() {
        line.style.route = Route::Elbow;
    }
    sheet.validate().unwrap();
    sheet
}

/// A document with a sheet of every kind.
pub fn full_document() -> Document {
    let mut sheets = vec![full_map(), map().sheets.remove(0)];
    sheets.extend(Kind::ALL.map(full_diagram));
    sheets[1].id = 77;
    Document {
        version: FORMAT_VERSION,
        sheets,
        original: original("document"),
    }
}
