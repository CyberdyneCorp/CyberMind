use cybermind_core::gantt::{Gantt, Grip};
use cybermind_core::geometry::pt;
use cybermind_core::*;

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn sheet() -> Sheet {
    let mut a = TopicTree::new("A");
    (a.content.start, a.content.due) = (Some(day("2026-03-02")), Some(day("2026-03-06")));
    let mut b = TopicTree::new("B");
    b.content.due = Some(day("2026-03-10"));
    b.content.labels = vec!["@Ana".into()];
    let mut hidden = TopicTree::new("Closed").with([b]);
    hidden.content.collapsed = true;
    Sheet::from_tree(
        "t",
        TopicTree::new("Root").with([a, hidden, TopicTree::new("C")]),
    )
}

#[test]
fn dated_topics_become_bars() {
    let sheet = sheet();
    let gantt = Gantt::new(&sheet, None, Some(day("2026-03-04")), 20., 0.);
    let [a, b] = &gantt.rows[..] else { panic!() };
    assert_eq!((a.bar.w, b.bar.w), (100., 20.));
    assert_eq!(b.bar.x - a.bar.x, 8. * 20.);
    assert_eq!(a.bar.x, a.start.since(gantt.first()) as f32 * 20.);
    let hit = |x: f32| {
        gantt
            .hit(pt(x, a.bar.center().y))
            .map(|(row, grip)| (row.id, grip))
    };
    assert_eq!(hit(a.bar.x + 2.), Some((a.id, Grip::Start)));
    assert_eq!(hit(a.bar.center().x), Some((a.id, Grip::Whole)));
    assert_eq!(hit(a.bar.right()), Some((a.id, Grip::End)));
    assert_eq!(hit(a.bar.right() + 20.), None);
    let texts = gantt.items.iter().filter_map(|item| match item {
        Primitive::Text(run) => Some(run.text.as_str()),
        _ => None,
    });
    assert_eq!(texts.collect::<Vec<_>>(), ["A", "B  ·  Ana"]);
}

#[test]
fn odd_dates_are_harmless() {
    let empty = Sheet::from_tree("t", TopicTree::new("Root"));
    assert!(Gantt::new(&empty, None, None, 20., 0.).rows.is_empty());
    let mut sheet = sheet();
    let ids = sheet.all();
    sheet.edit(ids[1], |c| c.start = Some(day("0001-01-01")));
    sheet.edit(ids[1], |c| c.due = Some(day("9999-12-31")));
    assert!(Gantt::new(&sheet, None, None, 20., 0.).items.len() < 20_000);
    // Due before it starts.
    sheet.edit(ids[1], |c| c.due = Some(day("0001-01-01")));
    sheet.edit(ids[1], |c| c.start = Some(day("2026-01-01")));
    assert!(
        Gantt::new(&sheet, None, None, 20., 0.)
            .rows
            .iter()
            .all(|row| row.bar.w > 0.)
    );
}

#[test]
fn own_themes_are_saved_and_checked() {
    let mut document = Document::from_sheet(sheet());
    let mut theme = Theme::by_id("ocean").customized();
    theme.background = Color::hex(0x101010);
    document.sheets[0].own_theme = Some(theme.clone().into());
    let json = document.to_json().unwrap();
    let back = Document::from_json(&json).unwrap();
    assert_eq!(back.sheets[0].look(), &theme);
    theme.branches = Vec::new().into();
    document.sheets[0].own_theme = Some(theme.into());
    assert!(Document::from_json(&document.to_json().unwrap()).is_err());
}
