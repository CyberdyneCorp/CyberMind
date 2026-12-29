//! State, database and class diagrams.

use cybermind_core::diagram::{Access, Direction, Key, Kind, LineKind, Mark, Row, Scope};
use cybermind_core::mermaid::{Chart, is_diagram_text, text, text_of};
use cybermind_core::templates::TEMPLATES;
use cybermind_core::{Document, Layout, Scene, Shape, Sheet, TopicId, TopicTree, tools};
use serde_json::json;

fn read(text: &str) -> Sheet {
    let sheet = Chart::read(text).expect(text).into_sheet("Test");
    sheet.validate().expect("sound");
    sheet
}

fn skipped(text: &str) -> Vec<String> {
    Chart::read(text).expect(text).skipped
}

fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut shapes = sheet.shapes().into_iter();
    let found = shapes.find(|id| sheet.content(*id).title == title);
    found.unwrap_or_else(|| panic!("no shape {title} in {:?}", facts(sheet)))
}

/// Everything the text has to say about a diagram, in any order.
fn facts(sheet: &Sheet) -> Vec<String> {
    let kind = sheet.diagram.unwrap().kind;
    let name = |id: TopicId| {
        let content = sheet.content(id);
        let parent = sheet.topic(id).parent.filter(|p| *p != sheet.root);
        let parent = parent.map(|parent| sheet.content(parent).title.clone());
        format!("{:?} {:?} in {parent:?}", content.title, sheet.shape_of(id))
    };
    let shapes = sheet.shapes().into_iter().map(|id| {
        let content = sheet.content(id);
        let rows: Vec<String> = content.rows.iter().map(|row| row.text(kind)).collect();
        let fill = content.style.fill;
        format!("{} «{}» {rows:?} {fill:?}", name(id), content.stereotype)
    });
    let lines = sheet.relationships.iter().map(|line| {
        let ends = (line.style.line, line.style.start, line.style.end);
        let texts = (&line.title, &line.start, &line.end);
        format!(
            "{} -> {} {ends:?} {texts:?}",
            name(line.from),
            name(line.to)
        )
    });
    let mut facts: Vec<String> = shapes.chain(lines).collect();
    facts.sort();
    facts
}

fn check_round_trip(sheet: &Sheet) -> String {
    let written = text(sheet);
    let chart = Chart::read(&written).unwrap_or_else(|e| panic!("{e:#}\n{written}"));
    assert!(chart.skipped.is_empty(), "{:?}\n{written}", chart.skipped);
    let again = chart.into_sheet("Test");
    assert_eq!(facts(sheet), facts(&again), "{written}");
    assert_eq!(sheet.diagram, again.diagram);
    written
}

/// Shapes do not overlap, and everything can be painted.
fn check_layout(sheet: &Sheet) {
    let layout = Layout::compute(sheet, sheet.look(), None);
    let shapes = sheet.shapes();
    for (n, a) in shapes.iter().enumerate() {
        for b in &shapes[n + 1..] {
            let nested = sheet.is_ancestor(*a, *b) || sheet.is_ancestor(*b, *a);
            let (one, two) = (layout.nodes[a].rect, layout.nodes[b].rect);
            let apart = !one.inflate(-0.5, -0.5).intersects(&two.inflate(-0.5, -0.5));
            assert!(nested || apart, "{one:?} on {two:?}");
        }
    }
    let scene = Scene::build(sheet, sheet.look(), &layout);
    assert!(scene.bounds().w.is_finite());
}

const STATES: &str = r##"stateDiagram-v2
  direction LR
  [*] --> Idle
  Idle : Waiting for work
  state "Busy: #quot;now#quot;" as busy {
    [*] --> Reading
    Reading --> Writing : read; next
    Writing --> [*]
    state inner {
      deep
    }
  }
  Idle --> busy : start
  state check <<choice>>
  busy --> check
  check --> Idle : again
  check --> [*]
  state split <<fork>>
  Idle --> split
  split --> A
  split --> B
  A --> A : wait
  note right of Idle : Nothing<br/>to do
  note left of B
    First line
    Second line
  end note
  classDef hot fill:#f96
  class A hot
  B:::hot --> A
"##;

#[test]
fn state_diagrams_are_read_and_written() {
    let sheet = read(STATES);
    let diagram = sheet.diagram.unwrap();
    assert_eq!(
        (diagram.kind, diagram.direction),
        (Kind::State, Direction::Right)
    );
    // `read; next` ends the text, and `next` is a state of its own.
    let busy = find(&sheet, "Busy: \"now\"");
    assert!(sheet.is_group(busy));
    for title in ["Reading", "Writing", "inner", "next"] {
        assert_eq!(sheet.topic(find(&sheet, title)).parent, Some(busy));
    }
    let shape = |title: &str| sheet.shape_of(find(&sheet, title));
    assert_eq!(shape("Waiting for work"), Shape::Rounded);
    assert_eq!(shape("Nothing\nto do"), Shape::Note);
    assert_eq!(shape("First line\nSecond line"), Shape::Note);
    let count = |shape: Shape| {
        let shapes = sheet.shapes().into_iter();
        shapes.filter(|id| sheet.shape_of(*id) == shape).count()
    };
    assert_eq!((count(Shape::Start), count(Shape::End)), (2, 2));
    assert_eq!((count(Shape::Diamond), count(Shape::Bar)), (1, 1));
    assert!(sheet.content(find(&sheet, "B")).style.fill.is_some());
    check_round_trip(&sheet);
    check_layout(&sheet);
}

#[test]
fn a_point_of_a_state_diagram_is_a_beginning_or_an_end() {
    let sheet = read("stateDiagram-v2\n  [*] --> Idle\n  Idle --> [*]\n");
    let shapes: Vec<Shape> = sheet
        .shapes()
        .into_iter()
        .map(|id| sheet.shape_of(id))
        .collect();
    assert_eq!(shapes, [Shape::Start, Shape::Rounded, Shape::End]);
}

#[test]
fn statements_that_are_not_understood_are_listed() {
    let states = skipped("stateDiagram-v2\n  A --> B\n  --\n  click A callback\n  A --> C\n");
    assert_eq!(states, ["Line 3: --", "Line 4: click A callback"]);
    let entities = skipped("erDiagram\n  A ||--o{ B : has\n  A ??? B\n");
    assert_eq!(entities, ["Line 3: A ??? B"]);
    let classes = skipped("classDiagram\n  A --> B\n  callback A \"x\"\n  A ~~> B\n");
    assert_eq!(classes, ["Line 3: callback A \"x\"", "Line 4: A ~~> B"]);
}

#[test]
fn what_has_no_end_is_an_error() {
    for text in [
        "stateDiagram-v2\n  state A {\n    B\n",
        "erDiagram\n  A {\n    string b\n",
        "classDiagram\n  class A {\n    +b\n",
        "classDiagram\n  namespace A {\n    class B\n",
    ] {
        let error = Chart::read(text).unwrap_err().to_string();
        assert!(error.contains("line 2"), "{error}");
    }
    for text in ["stateDiagram-v2\n  }\n", "classDiagram\n  }\n"] {
        assert!(Chart::read(text).is_err());
    }
    assert!(!is_diagram_text("sequenceDiagram\n  A->>B: hi"));
}

const ENTITIES: &str = r#"erDiagram
  CUSTOMER ||--o{ ORDER : places
  ORDER ||--|{ LINE-ITEM : "contains: all"
  CUSTOMER }|..o| "Delivery address" : uses
  CUSTOMER one or more to zero or one BOSS : has
  p[Person] only one optionally to many(0) p : knows
  CUSTOMER {
    string name PK "the #quot;full#quot; name"
    decimal(10,2) credit
    int region PK, FK
    string[] tags UK "a, b"
  }
  style CUSTOMER fill:#ffeeaa
"#;

#[test]
fn entity_diagrams_are_read_and_written() {
    let sheet = read(ENTITIES);
    let customer = find(&sheet, "CUSTOMER");
    let rows = &sheet.content(customer).rows;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].comment, "the \"full\" name");
    assert_eq!(rows[2].keys, [Key::Primary, Key::Foreign]);
    assert!(rows[0].has_key(Key::Primary) && rows[2].has_key(Key::Primary));
    let ends = |n: usize| {
        let style = sheet.relationships[n].style;
        (style.line, style.start, style.end)
    };
    assert_eq!(ends(0), (LineKind::Solid, Mark::One, Mark::ZeroOrMore));
    assert_eq!(ends(1), (LineKind::Solid, Mark::One, Mark::OneOrMore));
    assert_eq!(
        ends(2),
        (LineKind::Dashed, Mark::OneOrMore, Mark::ZeroOrOne)
    );
    assert_eq!(ends(3), (LineKind::Solid, Mark::OneOrMore, Mark::ZeroOrOne));
    assert_eq!(ends(4), (LineKind::Dashed, Mark::One, Mark::ZeroOrMore));
    check_round_trip(&sheet);
    check_layout(&sheet);
}

#[test]
fn attributes_are_typed_as_text() {
    let row = |text: &str| Row::parse(Kind::Entity, text);
    let full = row("string name uk,pk \"say \"hi\"\"");
    assert_eq!(full.keys, [Key::Primary, Key::Unique]);
    assert_eq!(full.comment, "say \"hi\"");
    assert_eq!(row(&full.text(Kind::Entity)), full);
    let short = row("name");
    assert_eq!(
        (short.kind.as_str(), short.name.as_str()),
        ("string", "name")
    );
    // Names that Mermaid cannot have are changed only in its text.
    let mut sheet = Sheet::new_diagram("Test", Kind::Entity);
    let mut entity = TopicTree::new("A");
    entity.content.rows = ["a/b 1st", "List<int> x,y"].map(row).to_vec();
    sheet.append(sheet.root, entity);
    let written = text(&sheet);
    assert!(
        written.contains("    a_b _1st\n    List_int_ x_y\n"),
        "{written}"
    );
}

const CLASSES: &str = r#"classDiagram
  direction RL
  class List~T~ {
    <<interface>>
    +int size
    -Map~string, List~T~~ index
    #find(T item, int from) T*
    ~reset()$
    +create()$ List~T~
  }
  Shape <|-- Circle
  Shape : +area() float
  <<abstract>> Shape
  Order "1" *-- "*" Line : has many
  Order "0..1" o-- Customer
  Order ..> Shape : draws
  Circle ..|> List
  Order --> Customer
  Order -- Line
  namespace Shop {
    class Order
    class Line["A line: big"]
    class Customer:::hot
  }
  classDef hot fill:#f96
  note for Order "Every order<br/>has a number"
  note "All of it"
"#;

#[test]
fn class_diagrams_are_read_and_written() {
    let sheet = read(CLASSES);
    let list = sheet.content(find(&sheet, "List<T>"));
    assert_eq!(list.stereotype, "interface");
    let rows = &list.rows;
    assert_eq!(rows[0].access, Some(Access::Public));
    assert_eq!(rows[1].name, "Map<string, List<T>> index");
    assert_eq!(rows[2].scope, Some(Scope::Abstract));
    assert_eq!(
        (rows[3].access, rows[3].scope),
        (Some(Access::Package), Some(Scope::Static))
    );
    assert_eq!(
        (rows[4].name.as_str(), rows[4].scope),
        ("create() List<T>", Some(Scope::Static))
    );
    assert!(rows[2].is_method() && !rows[0].is_method());
    let shape = sheet.content(find(&sheet, "Shape"));
    assert_eq!(
        (shape.rows.len(), shape.stereotype.as_str()),
        (1, "abstract")
    );
    let order = find(&sheet, "Order");
    assert_eq!(sheet.topic(order).parent, Some(find(&sheet, "Shop")));
    let composition = &sheet.relationships[1];
    assert_eq!(
        (composition.start.as_str(), composition.end.as_str()),
        ("1", "*")
    );
    assert_eq!(composition.style.start, Mark::Diamond);
    assert_eq!(sheet.relationships[0].style.start, Mark::Triangle);
    let written = check_round_trip(&sheet);
    assert!(written.contains("Map~string, List~T~~ index"), "{written}");
    check_layout(&sheet);
}

#[test]
fn members_are_typed_as_text() {
    for text in ["+name", "-pay(amount) bool$", "#x: int*", "~pkg()", "plain"] {
        assert_eq!(Row::parse(Kind::Class, text).text(Kind::Class), text);
    }
}

#[test]
fn special_signs_survive() {
    let title = "a: b; c {d} \"e\" #f <g> & `h`\nnext -- [i]";
    for kind in [Kind::State, Kind::Entity, Kind::Class] {
        let mut sheet = Sheet::new_diagram("Test", kind);
        let mut first = TopicTree::new(title);
        if kind.has_rows() {
            let row = match kind {
                Kind::Entity => "string x \"a; {b} #c\"",
                _ => "+a: b; {c} <d> \"e\" #f x<y",
            };
            first.content.rows = vec![Row::parse(kind, row)];
        }
        let a = sheet.append(sheet.root, first);
        let b = sheet.append(sheet.root, TopicTree::new("end"));
        let line = sheet.connect(a, b).unwrap();
        sheet.relationships[line].title = "x: y; {z} \"q\"".to_owned();
        check_round_trip(&sheet);
    }
}

#[test]
fn assistants_change_one_part_and_keep_the_rest() {
    let mut document = Document::from_sheet(read(STATES));
    let idle = find(&document.sheets[0], "Waiting for work");
    let start = document.sheets[0].shapes()[0];
    document.sheets[0].topic_mut(start).unwrap().position = Some((500., 60.));
    document.sheets[0].edit(idle, |content| content.note = "Kept".to_owned());
    let changed = text(&document.sheets[0]).replace("Waiting for work", "Ready");
    let count = document.sheets[0].topics.len();
    let args = json!({ "sheet": 1, "mermaid": changed });
    tools::call(&mut document, 0, "write_diagram", args).unwrap();
    let sheet = &document.sheets[0];
    assert_eq!(sheet.topics.len(), count);
    assert_eq!(sheet.content(idle).title, "Ready");
    assert_eq!(sheet.content(idle).note, "Kept");
    assert_eq!(sheet.topic(start).position, Some((500., 60.)));
}

#[test]
fn a_part_can_be_copied() {
    let sheet = read(CLASSES);
    let some = [find(&sheet, "Order"), find(&sheet, "A line: big")];
    let part = read(&text_of(&sheet, &some));
    assert_eq!((part.shapes().len(), part.relationships.len()), (2, 2));
    let sheet = read(STATES);
    let part = read(&text_of(&sheet, &[find(&sheet, "Busy: \"now\"")]));
    assert_eq!(part.shapes().len(), 8);
}

#[test]
fn files_keep_rows_and_line_ends() {
    for text in [STATES, ENTITIES, CLASSES] {
        let mut document = Document::from_sheet(read(text));
        document.sheet_id(0);
        let again = Document::from_json(&document.to_json().unwrap()).unwrap();
        assert_eq!(document.sheets[0], again.sheets[0]);
    }
}

#[test]
fn empty_diagrams_are_valid_text() {
    for kind in Kind::ALL {
        let sheet = Sheet::new_diagram("Test", kind);
        let written = text(&sheet);
        assert_eq!(read(&written).shapes().len(), 0, "{written}");
    }
}

#[test]
fn templates_of_diagrams_survive() {
    for template in &TEMPLATES {
        let document = template.document();
        let is_ours = |sheet: &&Sheet| {
            // Concept maps are written as flowcharts.
            let kind = sheet.diagram.map(|diagram| diagram.kind);
            matches!(kind, Some(Kind::State | Kind::Entity | Kind::Class))
        };
        for sheet in document.sheets.iter().filter(is_ours) {
            check_round_trip(sheet);
            check_layout(sheet);
        }
    }
}
