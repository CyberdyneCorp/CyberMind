use cybermind_core::*;

/// A tree with uneven branches, long titles, labels and icons.
fn tree(width: usize, depth: usize, seed: usize) -> TopicTree {
    let mut topic = TopicTree::new("word ".repeat(1 + (seed * 7) % 13));
    topic.content.labels = vec!["label".into(); seed % 3];
    topic.content.markers.star = seed.is_multiple_of(4);
    let callout = Callout {
        title: "remark ".repeat(1 + seed % 11),
        original: None,
    };
    topic.content.callouts = vec![callout; usize::from(seed % 5 == 1) * (1 + seed % 2)];
    if depth > 0 {
        let count = 1 + (seed + width) % width.max(1);
        topic.children = (0..count)
            .map(|i| tree(width, depth - 1, seed * 3 + i + 1))
            .collect();
    }
    topic
}

fn assert_no_overlap(sheet: &Sheet, context: &str) {
    let theme = Theme::by_id(&sheet.theme);
    let layout = Layout::compute(sheet, theme, None);
    let area = |node: &Node| layout.boxes[&node.id].area(node.rect);
    let nodes: Vec<_> = layout.iter().map(area).collect();
    for (i, a) in nodes.iter().enumerate() {
        assert!(a.w > 0. && a.x.is_finite(), "{context}: bad rect");
        for b in &nodes[i + 1..] {
            // Tolerate rounding where blocks touch.
            let hit = a.inflate(-0.5, -0.5).intersects(b);
            assert!(!hit, "{context}: {a:?} overlaps {b:?}");
        }
    }
}

#[test]
fn topics_never_overlap_in_any_structure_or_theme() {
    for structure in Structure::ALL {
        for seed in 0..6 {
            let mut sheet = Sheet::from_tree("t", tree(4, 3, seed));
            sheet.structure = structure;
            for theme in &theme::THEMES {
                sheet.theme = theme.id.to_string();
                assert_no_overlap(&sheet, &format!("{structure:?}/{}/{seed}", theme.id));
            }
        }
    }
}

#[test]
fn mixed_structures_do_not_overlap() {
    for outer in Structure::ALL {
        for inner in Structure::ALL {
            let mut sheet = Sheet::from_tree("t", tree(4, 3, 5));
            sheet.structure = outer;
            for child in sheet.topic(sheet.root).children.clone() {
                sheet.edit(child, |c| c.structure = Some(inner));
            }
            assert_no_overlap(&sheet, &format!("{outer:?} > {inner:?}"));
        }
    }
}

#[test]
fn boundaries_and_summaries_get_their_own_space() {
    for structure in Structure::ALL {
        let mut sheet = Sheet::from_tree("t", tree(5, 3, 4));
        sheet.structure = structure;
        let children = sheet.topic(sheet.root).children.clone();
        assert!(children.len() >= 3, "test needs several branches");
        sheet.add_boundary(&children[0..2]);
        let summary = sheet.add_summary(&children[1..3], "A summary").unwrap();
        sheet.append(summary, tree(3, 2, 3));
        assert_no_overlap(&sheet, &format!("{structure:?}"));
    }
}

#[test]
fn boundary_frames_enclose_only_their_topics() {
    for structure in [
        Structure::LogicRight,
        Structure::MindMap,
        Structure::OrgDown,
    ] {
        let mut sheet = Sheet::from_tree("t", tree(5, 2, 4));
        sheet.structure = structure;
        let children = sheet.topic(sheet.root).children.clone();
        sheet.add_boundary(&children[1..3]);
        let layout = Layout::compute(&sheet, Theme::by_id(""), None);
        let root = sheet.topic(sheet.root);
        let frame = layout
            .boundary(&sheet, root, children[1], children[2])
            .unwrap();
        for (index, child) in children.iter().enumerate() {
            let hit = frame.intersects(&layout.nodes[child].rect);
            assert_eq!(hit, (1..3).contains(&index), "{structure:?} child {index}");
        }
    }
}

#[test]
fn mind_map_is_balanced() {
    let branches = (0..6).map(|i| TopicTree::new(format!("b{i}")));
    let sheet = Sheet::from_tree("t", TopicTree::new("root").with(branches));
    let layout = Layout::compute(&sheet, Theme::by_id(""), None);
    let right = |id: &&TopicId| layout.nodes[*id].rect.x > 0.;
    let children = &sheet.topic(sheet.root).children;
    assert_eq!(children.iter().filter(right).count(), 3);
}

#[test]
fn collapsed_topics_hide_their_subtree() {
    let mut sheet = Sheet::from_tree("t", tree(4, 3, 2));
    let child = sheet.topic(sheet.root).children[0];
    let hidden = sheet.subtree(child).len() - 1;
    assert!(hidden > 0);
    sheet.edit(child, |c| c.collapsed = true);
    let layout = Layout::compute(&sheet, Theme::by_id(""), None);
    assert_eq!(layout.nodes[&child].hidden, hidden);
    assert_eq!(layout.order.len(), sheet.topics.len() - hidden);
}

#[test]
fn focus_shows_one_branch_only() {
    let mut sheet = Sheet::from_tree("t", tree(4, 3, 2));
    sheet.insert_floating((900., 900.), TopicTree::new("floating"));
    let child = sheet.topic(sheet.root).children[0];
    let layout = Layout::compute(&sheet, Theme::by_id(""), Some(child));
    assert_eq!(layout.order, sheet.subtree(child));
}

#[test]
fn text_wraps_within_the_limit() {
    let text = "a very long sentence with averyveryveryverylongwordinside it\nand a break";
    for max in [40., 90., 200.] {
        for line in font::wrap(text, 14., false, max) {
            assert!(font::width(&line, 14., false) <= max + 0.01, "{line:?}");
        }
    }
    assert_eq!(font::wrap("", 14., false, 50.), [""]);
}

#[test]
fn large_maps_lay_out_quickly() {
    let branch = |i| {
        TopicTree::new(format!("branch {i}")).with((0..20).map(|j| {
            TopicTree::new(format!("topic {j}"))
                .with((0..9).map(|k| TopicTree::new(format!("leaf {k}"))))
        }))
    };
    let sheet = Sheet::from_tree("big", TopicTree::new("root").with((0..25).map(branch)));
    assert!(sheet.topics.len() > 5000);
    let start = std::time::Instant::now();
    let layout = Layout::compute(&sheet, Theme::by_id(""), None);
    assert_eq!(layout.order.len(), sheet.topics.len());
    // Generous for debug builds; release takes a few milliseconds.
    assert!(start.elapsed().as_secs_f32() < 3., "{:?}", start.elapsed());
}

#[test]
fn table_cells_hold_their_topics_and_do_not_overlap() {
    for structure in [Structure::Table, Structure::Matrix] {
        for seed in 0..6 {
            let mut sheet = Sheet::from_tree("t", tree(4, 3, seed));
            sheet.structure = structure;
            let layout = Layout::compute(&sheet, Theme::by_id(""), None);
            let cells: Vec<Rect> = layout.cells().map(|(_, area)| area).collect();
            for (index, a) in cells.iter().enumerate() {
                let overlaps = |b: &Rect| a.inflate(-0.5, -0.5).intersects(&b.inflate(-0.5, -0.5));
                assert!(
                    !cells[index + 1..].iter().any(overlaps),
                    "{structure:?} {seed}"
                );
            }
            for node in layout.iter().skip(1) {
                let center = node.rect.center();
                assert_eq!(cells.iter().filter(|c| c.contains(center)).count(), 1);
            }
        }
    }
}

#[test]
fn labels_are_the_columns_of_a_matrix() {
    let cell = |title: &str, label: &str| {
        let mut topic = TopicTree::new(title);
        topic.content.labels = vec!["@Ana".into(), label.into()];
        topic
    };
    let rows = [
        TopicTree::new("r1").with([cell("a", "Mon"), cell("b", "Tue")]),
        TopicTree::new("r2").with([cell("c", "Tue"), cell("d", "Tue")]),
    ];
    let mut sheet = Sheet::from_tree("t", TopicTree::new("Week").with(rows));
    sheet.structure = Structure::Matrix;
    assert_eq!(sheet.columns(sheet.root), ["Mon", "Tue"]);
    let layout = Layout::compute(&sheet, Theme::by_id(""), None);
    let x = |title: &str| {
        let id = sheet
            .all()
            .into_iter()
            .find(|id| sheet.content(*id).title == title);
        layout.nodes[&id.unwrap()].rect.x
    };
    assert!(x("a") < x("b") && x("b") == x("c") && x("c") == x("d"));
    let headings = layout
        .cells
        .iter()
        .filter_map(|cell| cell.heading.as_deref());
    assert_eq!(headings.collect::<Vec<_>>(), ["Mon", "Tue"]);

    // XMind shows only columns that the file lists.
    let bytes = export::export(&Document::from_sheet(sheet), 0, None, export::Format::XMind);
    let back = import::open("a.xmind", &bytes.unwrap()).unwrap();
    let sheet = &back.sheets[0];
    assert_eq!(sheet.structure, Structure::Matrix);
    let mut empty = sheet.clone();
    for row in empty.topic(empty.root).children.clone() {
        empty.remove(row);
    }
    assert_eq!(empty.columns(empty.root), ["Mon", "Tue"]);
}

fn trip(structure: Structure) -> (Sheet, [TopicId; 3]) {
    let travel = TopicTree::new("Travel").with(["Train", "Tickets"].map(TopicTree::new));
    let topics = [TopicTree::new("Plan"), TopicTree::new("Pack"), travel];
    let mut sheet = Sheet::from_tree("t", TopicTree::new("Weekend trip").with(topics));
    sheet.structure = structure;
    let children = sheet.topic(sheet.root).children.clone();
    (sheet, children.try_into().unwrap())
}

fn compute(sheet: &Sheet) -> Layout {
    Layout::compute(sheet, sheet.look(), None)
}

#[test]
fn what_a_topic_shows_does_not_send_others_to_the_other_side() {
    let (mut sheet, topics) = trip(Structure::MindMap);
    let sides = |sheet: &Sheet| topics.map(|id| compute(sheet).nodes[&id].rect.x > 0.);
    let before = sides(&sheet);
    assert_eq!(before, [true, true, false]);
    let callout = Callout {
        title: "a remark that goes on for a while ".repeat(6),
        original: None,
    };
    sheet.edit(topics[0], |content| {
        content.callouts = vec![callout; 3];
        content.labels = vec!["label".into()];
        content.title = "Plan ".repeat(60);
    });
    assert_eq!(sides(&sheet), before);
    sheet.edit(topics[2], |content| content.collapsed = true);
    assert_eq!(sides(&sheet), before);
}

#[test]
fn a_topic_moved_by_hand_takes_only_its_branch_along() {
    for structure in Structure::ALL {
        let (mut sheet, [plan, pack, travel]) = trip(structure);
        let before = compute(&sheet);
        let below = sheet.topic(travel).children.clone();
        if !before.nodes[&travel].is_movable() {
            continue;
        }
        let place = before.nodes[&travel].rect.center();
        let root = before.nodes[&sheet.root].rect.center();
        // A little further, so nothing turns around.
        let offset = (place.x - root.x + 10., place.y - root.y + 20.);
        assert!(sheet.move_beside_parent(travel, Some(offset)));
        sheet.validate().unwrap();
        let after = compute(&sheet);
        for id in [sheet.root, plan, pack] {
            assert_eq!(
                after.nodes[&id].rect, before.nodes[&id].rect,
                "{structure:?}"
            );
        }
        for id in below.into_iter().chain([travel]) {
            let (old, new) = (
                before.nodes[&id].rect.center(),
                after.nodes[&id].rect.center(),
            );
            assert!(old.offset(10., 20.).distance(new) < 0.1, "{structure:?}");
        }
        assert!(matches!(after.nodes[&travel].link, layout::Link::Side(_)));
        // Every kind of line can be drawn.
        let scene = Scene::build(&sheet, sheet.look(), &after);
        assert!(scene.bounds().w.is_finite());
    }
}

#[test]
fn a_branch_turns_around_on_the_other_side() {
    let (mut sheet, [.., travel]) = trip(Structure::LogicRight);
    sheet.move_beside_parent(travel, Some((-300., 40.)));
    let layout = compute(&sheet);
    let topic = &layout.nodes[&travel];
    assert_eq!(topic.link, layout::Link::Side(layout::Dir::Left));
    for child in &sheet.topic(travel).children {
        assert!(layout.nodes[child].rect.right() < topic.rect.x);
    }
}

#[test]
fn relationships_go_around_other_topics() {
    for structure in [
        Structure::LogicRight,
        Structure::MindMap,
        Structure::OrgDown,
    ] {
        let (mut sheet, [plan, pack, travel]) = trip(structure);
        sheet.relate(plan, travel);
        sheet.relationships[0].title = "Book after planning".into();
        let layout = compute(&sheet);
        let curve = layout.relationship(&sheet, 0).unwrap();
        let title = layout::title_area("Book after planning", scene::bezier(&curve, 0.5)).unwrap();
        for id in [pack, sheet.root] {
            let rect = layout.nodes[&id].rect;
            assert!(
                !rect.intersects(&title),
                "{structure:?}: the title covers a topic"
            );
            let struck = (0..=50).any(|i| rect.contains(scene::bezier(&curve, i as f32 / 50.)));
            assert!(!struck, "{structure:?}: the line crosses a topic");
        }
    }
}

#[test]
fn relationships_bent_by_hand_stay_bent() {
    let (mut sheet, [plan, _, travel]) = trip(Structure::LogicRight);
    sheet.relate(plan, travel);
    sheet.relationships[0].bend = Some((150., -30.));
    for structure in Structure::ALL {
        sheet.structure = structure;
        let layout = compute(&sheet);
        let middle = scene::bezier(&layout.relationship(&sheet, 0).unwrap(), 0.5);
        let bend = layout.bend_to(&sheet.relationships[0], middle).unwrap();
        assert!(
            bend.distance(Point { x: 150., y: -30. }) < 0.1,
            "{structure:?}"
        );
    }
}
