use cybermind_core::export::{Format, board, export};
use cybermind_core::geometry::pt;
use cybermind_core::kanban::{Group, Grouping, State, move_card};
use cybermind_core::*;

fn task(title: &str, done: Option<bool>, progress: Option<u8>, labels: &[&str]) -> TopicTree {
    let mut tree = TopicTree::new(title);
    tree.content.markers.task = done;
    tree.content.markers.progress = progress;
    tree.content.labels = labels.iter().map(|label| label.to_string()).collect();
    tree
}

fn sheet() -> Sheet {
    let mut write = task("Write", Some(false), None, &["@Ana", "docs", "@ben"]);
    write.content.markers.priority = Some(2);
    write.content.due = "2026-05-04".parse().ok();
    let test = task("Test", Some(false), Some(3), &["@Ana"]);
    let ship = task("Ship", Some(true), None, &["release"]);
    let mut closed = TopicTree::new("Closed").with([test]);
    closed.content.collapsed = true;
    closed.content.labels = vec!["@Cleo".into(), "@".into(), " ".into()];
    let half = task("Half", None, Some(4), &[]);
    Sheet::from_tree(
        "t",
        TopicTree::new("Root").with([write, closed, ship, half, TopicTree::new("Idea")]),
    )
}

/// The columns with the titles of their cards.
fn shown(sheet: &Sheet, board: &Board) -> Vec<String> {
    let columns = board.columns.iter().map(|column| {
        let cards = column
            .cards
            .iter()
            .map(|card| &*sheet.content(card.id).title);
        format!(
            "{}: {}",
            column.group.name(),
            cards.collect::<Vec<_>>().join(", ")
        )
    });
    columns.collect()
}

fn grouped(sheet: &Sheet, by: Grouping) -> Vec<String> {
    shown(sheet, &Board::new(sheet, None, by, &[], 0.))
}

fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut all = sheet.all().into_iter();
    all.find(|id| sheet.content(*id).title == title).unwrap()
}

fn person(name: &str) -> Group {
    Group::Person(Some(name.to_owned()))
}

fn label(name: &str) -> Group {
    Group::Label(Some(name.to_owned()))
}

#[test]
fn tasks_are_in_every_column_they_belong_to() {
    let sheet = sheet();
    assert_eq!(
        grouped(&sheet, Grouping::Progress),
        ["To do: Write", "In progress: Test, Half", "Done: Ship"]
    );
    // Cleo has no task yet, and blank names are nobody.
    assert_eq!(
        grouped(&sheet, Grouping::Person),
        [
            "Ana: Write, Test",
            "ben: Write",
            "Cleo: ",
            "Nobody: Ship, Half"
        ]
    );
    assert_eq!(
        grouped(&sheet, Grouping::Priority),
        [
            "Priority 1: ",
            "Priority 2: Write",
            "Priority 3: ",
            "No priority: Test, Ship, Half"
        ]
    );
    assert_eq!(
        grouped(&sheet, Grouping::Label),
        ["docs: Write", "release: Ship", "No label: Test, Half"]
    );
    let closed = find(&sheet, "Closed");
    let board = Board::new(&sheet, Some(closed), Grouping::Progress, &[], 0.);
    assert_eq!(
        shown(&sheet, &board),
        ["To do: ", "In progress: Test", "Done: "]
    );
}

#[test]
fn columns_that_are_kept_stay_in_order() {
    let sheet = sheet();
    let board = |by, kept: &[Group]| shown(&sheet, &Board::new(&sheet, None, by, kept, 0.)).len();
    assert_eq!(board(Grouping::Person, &[person("Bo"), person("Ana")]), 5);
    let kept = [Group::Priority(None), Group::Priority(Some(5))];
    let board = Board::new(&sheet, None, Grouping::Priority, &kept, 0.);
    let names = board.columns.iter().map(|c| c.group.name());
    assert_eq!(
        names.skip(3).collect::<Vec<_>>(),
        ["Priority 5", "No priority"]
    );
}

#[test]
fn moving_a_card_changes_only_what_the_columns_stand_for() {
    use State::*;
    let states = [
        // A plain to-do.
        ((Some(false), None), InProgress, (Some(false), Some(4))),
        ((Some(false), None), Done, (Some(true), Some(8))),
        // Work that has begun keeps its progress.
        ((Some(false), Some(3)), InProgress, (Some(false), Some(3))),
        ((Some(false), Some(3)), ToDo, (Some(false), Some(0))),
        // Finished, with and without progress.
        ((Some(true), None), ToDo, (Some(false), None)),
        ((Some(true), Some(2)), InProgress, (Some(false), Some(2))),
        ((Some(true), Some(8)), InProgress, (Some(false), Some(4))),
        // Never was a to-do.
        ((None, Some(8)), ToDo, (None, Some(0))),
        ((None, Some(8)), InProgress, (None, Some(4))),
        ((None, Some(0)), Done, (Some(true), Some(8))),
    ];
    for ((done, progress), to, expected) in states {
        let mut content = task("x", done, progress, &["@Ana"]).content;
        let from = Group::Progress(State::of(&content.markers).unwrap());
        move_card(&mut content, &from, &Group::Progress(to));
        let markers = &content.markers;
        if from != Group::Progress(to) {
            assert_eq!((markers.task, markers.progress), expected);
        }
        assert_eq!(State::of(markers), Some(to));
        assert_eq!(content.labels, ["@Ana"]);
    }
}

#[test]
fn people_and_labels_are_replaced_where_they_stand() {
    let moved = |labels: &[&str], from: Group, to: Group| {
        let mut content = task("x", None, None, labels).content;
        move_card(&mut content, &from, &to);
        content.labels
    };
    let all = ["a", "@Ana", "b", "@Ben"];
    assert_eq!(
        moved(&all, person("Ana"), person("Cleo")),
        ["a", "@Cleo", "b", "@Ben"]
    );
    // Nobody is added twice.
    assert_eq!(
        moved(&all, person("Ana"), person("Ben")),
        ["a", "b", "@Ben"]
    );
    assert_eq!(
        moved(&["@Ana", "@ Ana"], person("Ana"), person("Cleo")),
        ["@Cleo"]
    );
    assert_eq!(moved(&all, person("Ana"), Group::Person(None)), ["a", "b"]);
    assert_eq!(
        moved(&["a"], Group::Person(None), person("Ana")),
        ["a", "@Ana"]
    );
    assert_eq!(
        moved(&all, label("b"), label("c")),
        ["a", "@Ana", "c", "@Ben"]
    );
    assert_eq!(
        moved(&all, label("b"), Group::Label(None)),
        ["@Ana", "@Ben"]
    );
    assert_eq!(moved(&all, label("b"), label("b")), all);
}

/// ` @Ana` was a label called "@Ana", and dropping a card there gave it to Ana.
#[test]
fn spaces_before_the_sign_of_a_person_change_nothing() {
    let ana = task("Hers", Some(false), None, &[" @Ana"]);
    let free = task("Free", Some(false), None, &[]);
    let sheet = Sheet::from_tree("t", TopicTree::new("Root").with([ana, free]));
    assert_eq!(
        grouped(&sheet, Grouping::Person),
        ["Ana: Hers", "Nobody: Free"]
    );
    assert_eq!(grouped(&sheet, Grouping::Label), ["No label: Hers, Free"]);
    let content = sheet.content(find(&sheet, "Hers"));
    assert_eq!(content.people().collect::<Vec<_>>(), ["Ana"]);
    assert_eq!(content.column(), "");
    let moved = |to| {
        let mut content = content.clone();
        move_card(&mut content, &person("Ana"), &to);
        content.labels
    };
    assert_eq!(moved(person("Ben")), ["@Ben"]);
    assert_eq!(moved(Group::Person(None)), [""; 0]);
    let mut content = content.clone();
    move_card(&mut content, &label("x"), &Group::Label(None));
    assert_eq!(content.labels, [" @Ana"]);
}

#[test]
fn a_moved_card_is_where_it_was_dropped() {
    for by in Grouping::ALL {
        let start = sheet();
        let board = Board::new(&start, None, by, &[], 0.);
        for from in &board.columns {
            for card in &from.cards {
                for to in &board.columns {
                    let mut sheet = start.clone();
                    sheet.edit(card.id, |c| move_card(c, &from.group, &to.group));
                    let after = Board::new(&sheet, None, by, &[], 0.);
                    let (column, _) = after.find(card.id, Some(&to.group)).unwrap();
                    assert_eq!(after.columns[column].group, to.group, "{by:?}");
                    sheet.validate().unwrap();
                }
            }
        }
    }
}

#[test]
fn cards_are_found_by_place_and_with_the_arrow_keys() {
    let sheet = sheet();
    let board = Board::new(&sheet, None, Grouping::Person, &[], 900.);
    let write = find(&sheet, "Write");
    let card = &board.columns[1].cards[0];
    assert_eq!(card.id, write);
    assert_eq!(board.card_at(card.rect.center()), Some((1, 0)));
    assert_eq!(board.card_at(pt(card.rect.x, 5000.)), None);
    assert_eq!(board.column_at(-100.), None);
    assert_eq!(board.find(write, Some(&person("ben"))), Some((1, 0)));
    assert_eq!(board.find(write, Some(&person("Cleo"))), Some((0, 0)));
    assert_eq!(board.find(sheet.root, None), None);
    assert_eq!(
        (board.beside((0, 0), true), board.beside((0, 1), true)),
        ((0, 1), (0, 1))
    );
    assert_eq!(board.beside((0, 0), false), (0, 0));
    // Cleo has no cards, so the way leads past her.
    assert_eq!(board.across((1, 0), true), Some((3, 0)));
    assert_eq!(board.across((3, 0), true), None);
    let inside = |column: &kanban::Column| {
        let mut rows = column.cards.windows(2);
        rows.all(|pair| !pair[0].rect.intersects(&pair[1].rect))
            && column
                .cards
                .iter()
                .all(|c| column.rect.union(&c.rect) == column.rect)
    };
    assert!(board.columns.iter().all(inside));
}

#[test]
fn odd_files_are_harmless() {
    let mut odd = task(
        &"long ".repeat(50_000),
        Some(false),
        Some(200),
        &["@", "@ ", "", "\n"],
    );
    odd.content.markers.priority = Some(255);
    let mut other = task("", None, Some(1), &[&"@x".repeat(5_000), "a\nb"]);
    other.content.markers.priority = Some(0);
    let sheet = Sheet::from_tree("t", odd.with([other]));
    let json = Document::from_sheet(sheet).to_json().unwrap();
    let document = Document::from_json(&json).unwrap();
    for by in Grouping::ALL {
        let board = Board::new(&document.sheets[0], None, by, &[], 0.);
        assert!(board.columns.len() <= 8 && board.bounds.h < 500., "{by:?}");
        for format in [Format::BoardPng, Format::BoardPdf, Format::MermaidKanban] {
            assert!(!kanban_export(&document.sheets[0], by, format).is_empty());
        }
    }
    let empty = Sheet::from_tree("t", TopicTree::new("Root"));
    assert!(Board::new(&empty, None, Grouping::Label, &[], 0.).is_empty());
    let empty = Document::from_sheet(empty);
    for format in Format::ALL.into_iter().filter(|format| format.is_board()) {
        let error = export(&empty, 0, None, format).unwrap_err().to_string();
        assert!(error.contains("no topic is a to-do"), "{error}");
    }
}

/// A card for each name joined all names again.
#[test]
fn a_task_with_thousands_of_names_is_quick() {
    let names: Vec<String> = (0..5_000).map(|n| format!("@Person {n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let tree = task("Shared", Some(false), None, &names);
    let sheet = Sheet::from_tree("t", tree);
    let start = std::time::Instant::now();
    let shared = Board::new(&sheet, None, Grouping::Person, &[], 0.);
    assert_eq!(shared.columns.len(), 5_001);
    assert_eq!(shared.columns[4_999].cards.len(), 1);
    // The text would have all names for each name.
    let error = board(&sheet, None, Grouping::Person, Format::MermaidKanban).unwrap_err();
    assert!(error.to_string().contains("too large"), "{error}");
    assert!(start.elapsed().as_secs() < 10);
}

fn kanban_export(sheet: &Sheet, by: Grouping, format: Format) -> Vec<u8> {
    board(sheet, None, by, format).unwrap()
}

#[test]
fn boards_become_mermaid_text() {
    let sheet = sheet();
    let text = |by| String::from_utf8(kanban_export(&sheet, by, Format::MermaidKanban)).unwrap();
    assert_eq!(
        text(Grouping::Progress),
        r#"kanban
  c0["To do"]
    c0t2["Write (due 2026-05-04)"]@{ assigned: "Ana, ben", priority: "High" }
  c1["In progress"]
    c1t4["Test"]@{ assigned: "Ana" }
    c1t6["Half"]
  c2["Done"]
    c2t5["Ship"]
"#
    );
    // Every card has its own id, also if a task has several.
    assert!(text(Grouping::Person).contains("c0t2[") && text(Grouping::Person).contains("c1t2["));
}

/// What real Mermaid 11 reads as something else than text.
#[test]
fn signs_with_a_meaning_in_mermaid_are_written_as_codes() {
    let title = "\"a\" *b* _c_ #1 %%{init: {}}%% style:#2 $x_1$";
    let tree = task(title, Some(false), None, &["@O\"Hara \\ *x* $1$"]);
    let sheet = Sheet::from_tree("t", tree);
    let text = kanban_export(&sheet, Grouping::Progress, Format::MermaidKanban);
    let text = String::from_utf8(text).unwrap();
    let card = text.lines().nth(2).unwrap();
    assert_eq!(
        card.trim(),
        "c0t1[\"#quot;a#quot; #42;b#42; #95;c#95; #35;1 #37;%{init#58; {}}#37;% \
         style#58;#35;2 x#95;1\"]@{ assigned: \"O#quot;Hara #92; #42;x#42; $1$\" }"
    );
}

/// Markdown took a backslash before another sign as an escape.
#[test]
fn backslashes_stay_in_mermaid_boards() {
    let tree = task(
        r"\\server\share \*.txt",
        Some(false),
        None,
        &[r"\\server\*"],
    );
    let sheet = Sheet::from_tree("t", tree);
    let text = kanban_export(&sheet, Grouping::Label, Format::MermaidKanban);
    assert_eq!(
        String::from_utf8(text).unwrap(),
        r##"kanban
  c0["#92;#92;server#92;#42;"]
    c0t1["#92;#92;server#92;share #92;#42;.txt"]
  c1["No label"]
"##
    );
}
