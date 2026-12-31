//! The slides of a presentation. They are made from the map and not stored.

use std::borrow::Cow;
use std::sync::Arc;

use crate::layout::Layout;
use crate::model::{Relationship, Shape, Sheet, Structure, TopicId, TopicStyle, TopicTree};
use crate::scene::{Primitive, Scene};
use crate::theme::{LineStyle, Paint, Theme, c, level};

/// Something to show to an audience.
#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    /// The topic it is about, or the whole sheet.
    pub topic: Option<TopicId>,
    /// What is pointed out one after the other.
    pub steps: Vec<TopicId>,
}

/// One slide for every topic with subtopics, and the whole map at the end. A
/// diagram is a single slide.
pub fn slides(sheet: &Sheet) -> Vec<Slide> {
    if sheet.is_diagram() {
        // The parts of a sequence only make sense together.
        let steps = if sheet.is_sequence() {
            Vec::new()
        } else {
            let mut shapes = sheet.shapes();
            shapes.retain(|id| !sheet.is_group(*id));
            shapes
        };
        return vec![Slide { topic: None, steps }];
    }
    let topics = sheet.all().into_iter();
    let mut slides: Vec<Slide> = topics
        .filter(|id| *id == sheet.root || !sheet.topic(*id).children.is_empty())
        .map(|id| Slide {
            topic: Some(id),
            steps: steps(sheet, id),
        })
        .collect();
    if slides.len() > 1 {
        slides.push(Slide {
            topic: None,
            steps: Vec::new(),
        });
    }
    slides
}

/// The subtopics, each summary after the topics it is about.
fn steps(sheet: &Sheet, id: TopicId) -> Vec<TopicId> {
    let topic = sheet.topic(id);
    let mut steps = Vec::new();
    for child in &topic.children {
        steps.push(*child);
        let summaries = topic.summaries.iter().filter(|s| s.last == *child);
        steps.extend(summaries.map(|summary| summary.topic));
    }
    steps
}

/// The slide on which a topic is explained, and the step at which it is
/// pointed out. A topic with a slide of its own is found there.
pub fn position(slides: &[Slide], id: TopicId) -> Option<(usize, usize)> {
    let own = slides.iter().position(|slide| slide.topic == Some(id));
    own.map(|index| (index, 0)).or_else(|| {
        slides.iter().enumerate().find_map(|(index, slide)| {
            let step = slide.steps.iter().position(|step| *step == id)?;
            Some((index, step + 1))
        })
    })
}

/// A sheet with only the topics of a slide, under the same ids. The whole map
/// has all branches open. `restyle` drops what only fits the map's own theme.
pub fn on_stage(sheet: &Sheet, slide: &Slide, restyle: bool) -> Sheet {
    let mut stage = match slide.topic {
        None => sheet.clone(),
        Some(id) => {
            let mut stage = Sheet::from_tree(sheet.title.clone(), TopicTree::new(""));
            stage.structure = sheet.structure;
            stage.theme.clone_from(&sheet.theme);
            stage.own_theme.clone_from(&sheet.own_theme);
            stage.root = id;
            stage.topics.clear();
            stage.topics.insert(id, sheet.topics[&id].clone());
            for step in &slide.steps {
                let mut topic = sheet.topic(*step).clone();
                topic.children.clear();
                topic.boundaries.clear();
                topic.summaries.clear();
                stage.topics.insert(*step, topic.into());
            }
            let shown = |id: &TopicId| stage.topics.contains_key(id);
            let lines = sheet.relationships.iter();
            stage.relationships = lines
                .filter(|line| shown(&line.from) && shown(&line.to))
                .map(|line| Relationship {
                    bend: None,
                    ..line.clone()
                })
                .collect();
            stage
        }
    };
    for topic in stage.topics.values_mut() {
        let topic = Arc::make_mut(topic);
        topic.content.collapsed = false;
        // Notes are for who presents, so there is no mark for them.
        topic.content.note.clear();
        if slide.topic.is_some() {
            // A slide has an arrangement of its own.
            topic.offset = None;
        }
        if restyle && !sheet.is_diagram() {
            let style = &topic.content.style;
            topic.content.style = TopicStyle {
                fill: style.fill,
                text: style.text.filter(|_| style.fill.is_some()),
                branch: style.branch,
                shape: style.shape.filter(|_| style.fill.is_some()),
                italic: style.italic,
                strike: style.strike,
                ..TopicStyle::default()
            };
        }
    }
    stage
}

/// Arrangements that work for one topic and its subtopics.
pub const ARRANGEMENTS: [Structure; 4] = [
    Structure::Brace,
    Structure::LogicRight,
    Structure::OrgDown,
    Structure::MindMap,
];

/// Arranges a slide so that its text is as large as possible in a window of
/// this shape, which is its width divided by its height.
pub fn arrange(stage: &mut Sheet, theme: &Theme, aspect: f32) -> Layout {
    let scale = |layout: &Layout| {
        let area = layout.bounds();
        (aspect / area.w.max(1.)).min(1. / area.h.max(1.))
    };
    let mut layouts = ARRANGEMENTS.map(|structure| {
        stage.structure = structure;
        let layout = Layout::compute(stage, theme, None);
        (structure, scale(&layout), layout)
    });
    // The first one of several that are equally good.
    layouts.sort_by(|a, b| b.1.total_cmp(&a.1));
    let [(structure, _, layout), ..] = layouts;
    stage.structure = structure;
    layout
}

/// Starts all lines of a subtopic at the same place when the subtopics are a
/// list, as beside a brace.
pub fn align_lines(stage: &Sheet, scene: &mut Scene) {
    if !matches!(stage.structure, Structure::Brace | Structure::LogicRight) {
        return;
    }
    for piece in &scene.pieces {
        if piece.is_line || piece.topic == stage.root {
            continue;
        }
        let items = &mut scene.items[piece.items.clone()];
        let left = |item: &Primitive| match item {
            Primitive::Text(run) => run.at.x,
            _ => f32::INFINITY,
        };
        let first = items.iter().map(left).fold(f32::INFINITY, f32::min);
        for item in items {
            if let Primitive::Text(run) = item {
                run.at.x = first;
            }
        }
    }
}

/// Themes for a large screen: black, midnight and light.
pub static LOOKS: [Theme; 3] = [
    Theme {
        id: Cow::Borrowed("stage-black"),
        name: Cow::Borrowed("Black"),
        background: c(0x000000),
        text: c(0xffffff),
        root: c(0x7a9dff),
        branches: Cow::Borrowed(&BRIGHT),
        line: LineStyle::Curve,
        line_width: 3.,
        tapered: false,
        levels: [
            level(Shape::Plain, Paint::Bare, 32., true),
            level(Shape::Plain, Paint::Bare, 23., false),
            level(Shape::Plain, Paint::Bare, 17., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("stage-midnight"),
        name: Cow::Borrowed("Midnight"),
        background: c(0x0b1030),
        text: c(0xf2f4ff),
        root: c(0x5a7dff),
        branches: Cow::Borrowed(&BRIGHT),
        line: LineStyle::Curve,
        line_width: 3.,
        tapered: false,
        levels: [
            level(Shape::Rounded, Paint::Filled, 30., true),
            level(Shape::Rounded, Paint::Tinted, 21., true),
            level(Shape::Rounded, Paint::Tinted, 16., false),
        ],
    },
    Theme {
        id: Cow::Borrowed("stage-light"),
        name: Cow::Borrowed("Light"),
        background: c(0xf7f8fc),
        text: c(0x171a2b),
        root: c(0x2a2f7a),
        branches: Cow::Borrowed(&[
            c(0x3a63e0),
            c(0x0d8f80),
            c(0xd9611f),
            c(0xc2358c),
            c(0x7a4fd0),
            c(0x4f8a24),
        ]),
        line: LineStyle::Curve,
        line_width: 3.,
        tapered: false,
        levels: [
            level(Shape::Rounded, Paint::Filled, 30., true),
            level(Shape::Rounded, Paint::Filled, 21., true),
            level(Shape::Rounded, Paint::Tinted, 16., false),
        ],
    },
];

const BRIGHT: [crate::color::Color; 6] = [
    c(0x7a9dff),
    c(0x5fe0b5),
    c(0xffb057),
    c(0xff7fb8),
    c(0xb794ff),
    c(0x6fd3ff),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::Kind;

    fn map() -> Sheet {
        let leaf = |title: &str| TopicTree::new(title);
        Sheet::from_tree(
            "Test",
            leaf("Root").with([
                leaf("A").with([leaf("A1").with([leaf("deep")]), leaf("A2")]),
                leaf("B"),
            ]),
        )
    }

    fn find(sheet: &Sheet, title: &str) -> TopicId {
        let mut all = sheet.all().into_iter();
        all.find(|id| sheet.content(*id).title == title).unwrap()
    }

    fn titles(sheet: &Sheet) -> Vec<(String, Vec<String>)> {
        let title = |id: &TopicId| sheet.content(*id).title.clone();
        slides(sheet)
            .iter()
            .map(|slide| {
                let name = slide.topic.as_ref().map_or("*".to_owned(), title);
                (name, slide.steps.iter().map(title).collect())
            })
            .collect()
    }

    #[test]
    fn every_topic_with_subtopics_is_a_slide() {
        let mut sheet = map();
        let a = find(&sheet, "A");
        sheet.edit(a, |content| content.collapsed = true);
        let list = |titles: &[&str]| titles.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        let expected = [
            ("Root".to_owned(), list(&["A", "B"])),
            ("A".to_owned(), list(&["A1", "A2"])),
            ("A1".to_owned(), list(&["deep"])),
            ("*".to_owned(), vec![]),
        ];
        assert_eq!(titles(&sheet), expected);
    }

    #[test]
    fn a_single_topic_is_one_slide() {
        let sheet = Sheet::from_tree("Test", TopicTree::new("Root"));
        assert_eq!(titles(&sheet), [("Root".to_owned(), vec![])]);
    }

    #[test]
    fn a_summary_comes_after_its_topics() {
        let mut sheet = map();
        let (a1, a) = (find(&sheet, "A1"), find(&sheet, "A"));
        let summary = sheet.add_summary(&[a1], "sum").unwrap();
        assert_eq!(steps(&sheet, a), [a1, summary, find(&sheet, "A2")]);
        // It can be drawn, too.
        let slide = &slides(&sheet)[1];
        let mut stage = on_stage(&sheet, slide, true);
        let layout = arrange(&mut stage, &LOOKS[0], 1.6);
        assert!(layout.nodes.contains_key(&summary));
    }

    #[test]
    fn topics_are_found_on_their_slides() {
        let sheet = map();
        let slides = slides(&sheet);
        let at = |title| position(&slides, find(&sheet, title));
        assert_eq!(at("A"), Some((1, 0)));
        assert_eq!(at("B"), Some((0, 2)));
        assert_eq!(at("deep"), Some((2, 1)));
    }

    #[test]
    fn a_slide_shows_its_topics_and_leaves_the_map_alone() {
        let mut sheet = map();
        let a = find(&sheet, "A");
        sheet.edit(a, |content| content.collapsed = true);
        let before = sheet.clone();
        let slides = slides(&sheet);
        for look in &LOOKS {
            for slide in &slides {
                let mut stage = on_stage(&sheet, slide, true);
                let layout = arrange(&mut stage, look, 1.6);
                let count = match slide.topic {
                    Some(_) => slide.steps.len() + 1,
                    None => 6,
                };
                assert_eq!(layout.order.len(), count);
            }
        }
        assert_eq!(sheet, before);
    }

    #[test]
    fn every_topic_has_its_part_of_the_scene() {
        let sheet = map();
        let layout = Layout::compute(&sheet, sheet.look(), None);
        let scene = Scene::build(&sheet, sheet.look(), &layout);
        for id in sheet.all() {
            let has = |is_line| {
                let mut pieces = scene.pieces.iter();
                pieces.any(|piece| piece.topic == id && piece.is_line == is_line)
            };
            assert!(has(false));
            assert_eq!(has(true), id != sheet.root);
        }
        let ends = scene.pieces.windows(2);
        assert!(ends.into_iter().all(|p| p[0].items.end <= p[1].items.start));
    }

    #[test]
    fn a_diagram_is_one_slide_with_its_shapes() {
        let mut sheet = Sheet::new_diagram("Flow", Kind::Flowchart);
        let root = sheet.root;
        let ids = ["a", "b"].map(|title| sheet.append(root, TopicTree::new(title)));
        sheet.connect(ids[0], ids[1]);
        let slides = slides(&sheet);
        assert_eq!(slides.len(), 1);
        assert_eq!(slides[0].steps, ids);
    }

    #[test]
    fn lines_beside_a_brace_start_at_the_same_place() {
        let tree = TopicTree::new("Root").with([TopicTree::new("a long line\nshort")]);
        let mut sheet = Sheet::from_tree("Test", tree);
        let starts = |sheet: &Sheet| {
            let layout = Layout::compute(sheet, &LOOKS[0], None);
            let mut scene = Scene::build(sheet, &LOOKS[0], &layout);
            align_lines(sheet, &mut scene);
            let texts = scene.items.iter().filter_map(|item| match item {
                Primitive::Text(run) if run.text != "Root" => Some(run.at.x),
                _ => None,
            });
            texts.collect::<Vec<_>>()
        };
        sheet.structure = Structure::Brace;
        assert!(matches!(starts(&sheet)[..], [a, b] if a == b));
        sheet.structure = Structure::OrgDown;
        assert!(matches!(starts(&sheet)[..], [a, b] if a < b));
    }
}
