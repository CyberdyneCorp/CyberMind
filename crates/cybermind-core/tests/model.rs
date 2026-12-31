use cybermind_core::*;

fn sheet() -> Sheet {
    let branch = |name: &str| {
        TopicTree::new(name).with([
            TopicTree::new(format!("{name}1")),
            TopicTree::new(format!("{name}2")),
        ])
    };
    let root = TopicTree::new("root").with([branch("a"), branch("b"), branch("c")]);
    Sheet::from_tree("test", root)
}

fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut all = sheet.all().into_iter();
    all.find(|id| sheet.content(*id).title == title).unwrap()
}

fn titles(sheet: &Sheet, parent: &str) -> Vec<String> {
    let children = &sheet.topic(find(sheet, parent)).children;
    children
        .iter()
        .map(|c| sheet.content(*c).title.clone())
        .collect()
}

#[test]
fn moves_within_and_between_parents() {
    let mut sheet = sheet();
    let (a, b, c) = (find(&sheet, "a"), find(&sheet, "b"), find(&sheet, "c"));
    assert!(sheet.move_to(a, sheet.root, 3));
    assert_eq!(titles(&sheet, "root"), ["b", "c", "a"]);
    assert!(sheet.move_to(a, sheet.root, 0));
    assert_eq!(titles(&sheet, "root"), ["a", "b", "c"]);
    assert!(sheet.move_to(c, b, 1));
    assert_eq!(titles(&sheet, "b"), ["b1", "c", "b2"]);
    sheet.validate().unwrap();
}

#[test]
fn refuses_moves_that_would_make_a_cycle() {
    let mut sheet = sheet();
    let (a, a1) = (find(&sheet, "a"), find(&sheet, "a1"));
    let before = sheet.clone();
    assert!(!sheet.move_to(a, a1, 0));
    assert!(!sheet.move_to(a, a, 0));
    assert!(!sheet.move_to(sheet.root, a, 0));
    assert!(!sheet.remove(sheet.root));
    assert_eq!(sheet, before);
}

#[test]
fn removing_a_topic_repairs_everything_that_pointed_at_it() {
    let mut sheet = sheet();
    let [a, b, c] = ["a", "b", "c"].map(|t| find(&sheet, t));
    assert!(sheet.add_boundary(&[a, c]));
    let summary = sheet.add_summary(&[a], "sum").unwrap();
    assert!(sheet.relate(a, b));
    assert!(sheet.relate(summary, c));
    sheet.remove(a);
    sheet.validate().unwrap();
    let root = sheet.topic(sheet.root);
    assert_eq!((root.boundaries[0].first, root.boundaries[0].last), (b, c));
    assert!(root.summaries.is_empty());
    assert!(sheet.get(summary).is_none());
    assert!(sheet.relationships.is_empty());
}

#[test]
fn deleting_a_summary_topic_removes_its_bracket() {
    let mut sheet = sheet();
    let a = find(&sheet, "a");
    let summary = sheet.add_summary(&[a], "sum").unwrap();
    assert!(sheet.is_summary(summary));
    assert!(sheet.remove(summary));
    assert!(sheet.topic(sheet.root).summaries.is_empty());
    sheet.validate().unwrap();
}

#[test]
fn remove_single_keeps_the_children_in_place() {
    let mut sheet = sheet();
    sheet.remove_single(find(&sheet, "b"));
    assert_eq!(titles(&sheet, "root"), ["a", "b1", "b2", "c"]);
    sheet.validate().unwrap();
}

#[test]
fn insert_parent_wraps_a_topic() {
    let mut sheet = sheet();
    let b = find(&sheet, "b");
    sheet.insert_parent(b, Content::titled("group")).unwrap();
    assert_eq!(titles(&sheet, "root"), ["a", "group", "c"]);
    assert_eq!(titles(&sheet, "group"), ["b"]);
    sheet.validate().unwrap();
}

#[test]
fn insert_parent_keeps_what_covers_the_topic() {
    let mut sheet = sheet();
    let [a, b, c] = ["a", "b", "c"].map(|title| find(&sheet, title));
    let end = sheet.add_summary(&[b], "sum").unwrap();
    sheet.append(end, TopicTree::new("work"));
    sheet.add_boundary(&[b]);
    sheet.add_boundary(&[a, b]);
    sheet.add_boundary(&[b, c]);
    let group = sheet.insert_parent(b, Content::titled("group")).unwrap();
    sheet.validate().unwrap();
    find(&sheet, "work");
    let root = sheet.topic(sheet.root);
    let summary = &root.summaries[0];
    assert_eq!((summary.first, summary.last), (group, group));
    let frames = root.boundaries.iter().map(|b| (b.first, b.last));
    let expected = [(group, group), (a, group), (group, c)];
    assert_eq!(frames.collect::<Vec<_>>(), expected);
}

#[test]
fn floating_topics_can_be_detached_and_reattached() {
    let mut sheet = sheet();
    let (a, b) = (find(&sheet, "a"), find(&sheet, "b"));
    assert!(sheet.move_floating(a, (10., 20.)));
    assert_eq!(sheet.floating, [a]);
    assert!(sheet.move_floating(a, (30., 40.)));
    assert_eq!(sheet.floating, [a]);
    sheet.validate().unwrap();
    assert!(sheet.move_to(a, b, 0));
    assert!(sheet.floating.is_empty());
    assert_eq!(sheet.topic(a).position, None);
    sheet.validate().unwrap();
}

#[test]
fn topmost_ignores_descendants_of_selected_topics() {
    let sheet = sheet();
    let ids = ["a1", "a", "b2"].map(|t| find(&sheet, t));
    assert_eq!(sheet.topmost(&ids), [ids[1], ids[2]]);
}

#[test]
fn undo_and_redo_restore_exact_documents() {
    let mut history = History::new(Document::from_sheet(sheet()));
    let original = history.document().clone();
    history.change(|d| {
        let root = d.sheets[0].root;
        d.sheets[0].append(root, TopicTree::new("new"));
    });
    let edited = history.document().clone();
    assert!(history.undo());
    assert_eq!(history.document(), &original);
    assert!(history.redo());
    assert_eq!(history.document(), &edited);
    assert!(!history.redo());
}

#[test]
fn unchanged_edits_are_not_undo_steps() {
    let mut history = History::new(Document::from_sheet(sheet()));
    assert!(!history.change(|_| ()).1);
    assert!(!history.can_undo());
}

#[test]
fn merged_edits_undo_together() {
    let mut history = History::new(Document::from_sheet(sheet()));
    let original = history.document().clone();
    for title in ["x", "xy", "xyz"] {
        history.change_merged("title", |d| {
            let root = d.sheets[0].root;
            d.sheets[0].edit(root, |c| c.title = title.into());
        });
    }
    assert!(history.undo());
    assert_eq!(history.document(), &original);
}

#[test]
fn json_round_trips() {
    let mut sheet = sheet();
    let a = find(&sheet, "a");
    sheet.add_summary(&[a], "sum");
    sheet.insert_floating((5., 6.), TopicTree::new("free"));
    let document = Document::from_sheet(sheet);
    let json = document.to_json().unwrap();
    assert_eq!(Document::from_json(&json).unwrap(), document);
}

#[test]
fn damaged_files_are_rejected() {
    let json = Document::from_sheet(sheet()).to_json().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let broken = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut copy = value.clone();
        edit(&mut copy);
        Document::from_json(&copy.to_string()).is_err()
    };
    // A child pointing back at the root: a cycle.
    assert!(broken(
        &|v| v["sheets"][0]["topics"][1]["children"] = serde_json::json!([1])
    ));
    assert!(broken(
        &|v| v["sheets"][0]["topics"][1]["children"] = serde_json::json!([999])
    ));
    assert!(broken(&|v| v["sheets"][0]["root"] = 999.into()));
    assert!(broken(&|v| v["sheets"] = serde_json::json!([])));
    assert!(broken(&|v| v["version"] = 99.into()));
    value["sheets"][0]["title"] = "still fine".into();
    assert!(Document::from_json(&value.to_string()).is_ok());
}

#[test]
fn links_follow_copies_and_end_with_their_topic() {
    let mut sheet = Sheet::from_tree("S", TopicTree::new("Root"));
    let group = sheet.append(sheet.root, TopicTree::new("Group"));
    let [a, b] = ["a", "b"].map(|title| sheet.append(group, TopicTree::new(title)));
    let outside = sheet.append(sheet.root, TopicTree::new("Outside"));
    assert!(sheet.link_topics(a, b) && sheet.link_topics(b, outside));
    assert!(!sheet.link_topics(a, a));

    let copy = sheet.append(sheet.root, sheet.tree(group));
    let [a2, b2] = sheet.topic(copy).children[..] else {
        panic!()
    };
    assert_eq!(sheet.content(a2).linked_topic(), Some(b2));
    assert_eq!(sheet.content(b2).linked_topic(), Some(outside));

    let mut tree = sheet.tree(group);
    tree.drop_outside_links();
    let mut other = Sheet::from_tree("O", TopicTree::new("Root"));
    let pasted = other.append(other.root, tree);
    let [a3, b3] = other.topic(pasted).children[..] else {
        panic!()
    };
    assert_eq!(other.content(a3).linked_topic(), Some(b3));
    assert_eq!(other.content(b3).link, None);

    sheet.remove(outside);
    assert_eq!(sheet.content(b).link, None);
    assert_eq!(sheet.content(a).linked_topic(), Some(b));
    sheet.validate().unwrap();
    let json = Document::from_sheet(sheet).to_json().unwrap();
    let broken = json.replace(&format!("\"topic\": {}", b.0), "\"topic\": 99");
    assert!(Document::from_json(&json).is_ok() && Document::from_json(&broken).is_err());
}

#[test]
fn file_names_cannot_lead_elsewhere() {
    use cybermind_core::target::file_name;
    for (path, name) in [
        ("../../a.txt", "a.txt"),
        ("C:\\x\\b.pdf", "b.pdf"),
        ("..", "file"),
        ("", "file"),
        (".bashrc", "bashrc"),
        ("a:b?.md", "ab.md"),
    ] {
        assert_eq!(file_name(path), name);
    }
}

#[test]
fn ids_are_random_where_several_people_edit() {
    let mut sheet = sheet();
    sheet.ids = Ids::random(20, ids::Random::new(7));
    let tree = TopicTree::new("new").with([TopicTree::new("below")]);
    let root = sheet.root;
    let new = sheet.append(root, tree);
    let copy = sheet.paste(root, vec![sheet.tree(new)], &[])[0];
    let below = sheet.topic(copy).children[0];
    sheet.validate().unwrap();
    for id in [new, copy, below] {
        assert!(id.0 > 20 && id.0 < 1 << 52, "{id:?}");
    }

    // Sheets too, because links name them.
    let mut document = Document::from_sheet(sheet.clone());
    let chart = document.turn_into_flowchart(0, new);
    assert!(document.sheets[chart].id > 1000);

    // A file goes on counting, above all ids in use.
    let json = Document::from_sheet(sheet).to_json().unwrap();
    let mut read = Document::from_json(&json).unwrap();
    let next = read.sheets[0].append(root, TopicTree::new("next"));
    let highest = [new, copy, below].into_iter().max().unwrap();
    assert!(next > highest);
    let another = read.sheets[0].append(root, TopicTree::new("another"));
    assert_eq!(another.0, next.0 + 1);
}

#[test]
fn refuses_files_that_leave_no_ids() {
    let mut json = Document::from_sheet(sheet()).to_json().unwrap();
    let next = json.rfind("\"next_id\": ").unwrap();
    let end = json[next..].find('\n').unwrap() + next;
    json.replace_range(next..end, &format!("\"next_id\": {}", u64::MAX));
    let refused = Document::from_json(&json).unwrap_err().to_string();
    assert!(refused.contains("too large"), "{refused}");
}

#[test]
fn refuses_to_move_a_topic_into_its_own_summary() {
    let mut sheet = sheet();
    let [a, b] = ["a", "b"].map(|title| find(&sheet, title));
    let summary = sheet.add_summary(&[a], "sum").unwrap();
    let below = sheet.append(summary, TopicTree::new("below"));
    let before = sheet.clone();
    // The summary would go away, and the topic with it.
    assert!(!sheet.move_to(a, summary, 0));
    assert!(!sheet.move_to(a, below, 0));
    assert_eq!(sheet, before);

    // One over several topics stays.
    sheet.topic_mut(sheet.root).unwrap().summaries[0].last = b;
    assert!(sheet.move_to(a, below, 0));
    assert_eq!(titles(&sheet, "below"), ["a"]);
    sheet.validate().unwrap();
}

#[test]
fn places_by_hand_are_saved_and_end_with_the_parent() {
    let mut sheet = sheet();
    let id = sheet.topic(sheet.root).children[0];
    let other = sheet.topic(sheet.root).children[1];
    sheet.relate(id, other);
    sheet.relationships[0].bend = Some((3., -4.5));
    assert!(!sheet.move_beside_parent(sheet.root, Some((1., 1.))));
    assert!(sheet.move_beside_parent(id, Some((-120., 40.5))));
    let document = Document::from_sheet(sheet.clone());
    let opened = Document::from_json(&document.to_json().unwrap()).unwrap();
    assert_eq!(opened.sheets[0].topic(id).offset, Some((-120., 40.5)));
    assert_eq!(opened.sheets[0].relationships[0].bend, Some((3., -4.5)));

    let mut moved = sheet.clone();
    moved.move_to(id, other, 0);
    assert_eq!(moved.topic(id).offset, None);
    let mut freed = sheet.clone();
    freed.move_floating(id, (9., 9.));
    assert_eq!(freed.topic(id).offset, None);

    sheet.move_beside_parent(id, Some((f32::NAN, 0.)));
    assert!(sheet.validate().is_err());
}
