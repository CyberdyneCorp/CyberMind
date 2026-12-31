//! Presenting a sheet: which slide is shown, and how the view gets there.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use cybermind_core::deck::{self, LOOKS, Slide};
use cybermind_core::{Layout, Point, Rect, Scene, Sheet, Structure, Theme, TopicId};
use gpui::{Bounds, Context, KeyDownEvent, Pixels, Task, Window, px};
use serde::{Deserialize, Serialize};
use web_time::Instant;

use super::Editor;
use super::camera::Camera;
use super::ink::{Ink, Page};
use super::presenter::{self, Screen};
use crate::commands::Command;
use crate::platform::toggle_full_screen;

/// How long the way to the next slide takes, in seconds.
const TRAVEL: f32 = 0.8;
/// How fast topics light up; larger is quicker.
const SPEED: f32 = 8.;
/// The controls disappear when the pointer rests for so many seconds.
const REST: f32 = 3.;
/// How long the laser pointer leaves a trail, in seconds.
pub(super) const TRAIL: f32 = 0.35;

/// How bright a topic is after its turn, which is also when it is fully there.
pub(super) const PAST: f32 = 0.62;
const DIMMED: f32 = 0.3;
const ASIDE: f32 = 0.12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Movement {
    /// A slide for each topic. Going deeper zooms into the topic.
    #[default]
    Slides,
    /// The camera flies over the map as it is.
    Flight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    #[default]
    Black,
    Midnight,
    Light,
    /// The theme of the map.
    Map,
}

/// What is seen of the topics that come later on a slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reveal {
    #[default]
    Dimmed,
    Hidden,
    /// All at once, without steps.
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arrangement {
    /// Whatever makes the text largest.
    #[default]
    Best,
    /// As in the map.
    Map,
    As(Structure),
}

/// What the user likes, for the next time too.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub movement: Movement,
    pub look: Look,
    pub reveal: Reveal,
    pub arrangement: Arrangement,
    /// Between two steps when it plays by itself.
    pub seconds: u32,
    pub full_screen: bool,
    /// The slides have a window of their own.
    pub presenter_view: bool,
    /// Of the notes in the presenter view.
    pub note_size: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            movement: Movement::default(),
            look: Look::default(),
            reveal: Reveal::default(),
            arrangement: Arrangement::default(),
            seconds: 5,
            full_screen: true,
            presenter_view: false,
            note_size: 18,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Panel {
    Overview,
    Settings,
}

/// A slide that is ready to be drawn.
pub(super) struct Shot {
    pub layout: Layout,
    pub scene: Scene,
}

/// The way of the camera, from 0 to 1.
#[derive(Clone, Copy)]
struct Way {
    from: Camera,
    to: Camera,
}

/// The slide before, while it goes away.
pub(super) struct Leaving {
    pub shot: Rc<Shot>,
    /// The topic that both slides show. It stays while the rest changes.
    pub shared: Option<TopicId>,
    pub topic: Option<TopicId>,
    way: Way,
}

pub struct Stage {
    pub(super) slides: Vec<Slide>,
    pub(super) index: usize,
    /// How many of the steps of the slide were made.
    pub(super) step: usize,
    pub(super) shot: Rc<Shot>,
    pub(super) leaving: Option<Leaving>,
    way: Option<Way>,
    set_off: Instant,
    pub(super) camera: Camera,
    /// The user moved the view, so it stays there until the next step.
    moved: bool,
    /// How bright topics are right now.
    pub(super) light: HashMap<TopicId, f32>,
    /// The middle of the glow behind the current topic.
    pub(super) glow: Point,
    drawn_at: Instant,
    pub(super) began: Instant,
    /// The time of the last step, while it plays by itself.
    pub(super) playing: Option<Instant>,
    pub(super) is_black: bool,
    pub(super) shows_notes: bool,
    pub(super) panel: Option<Panel>,
    /// Where the laser pointer was.
    pub(super) laser: Option<Vec<(gpui::Point<Pixels>, Instant)>>,
    /// The colour of the pen, while it is used.
    pub(super) pen: Option<usize>,
    pub(super) ink: Ink,
    pub(super) pointer_moved: Instant,
    pub(super) is_on_bar: bool,
    /// The window of the audience.
    pub(super) screen: Option<Screen>,
    /// The next slide for the presenter view, by its index.
    pub(super) next: Option<(usize, Rc<Shot>)>,
    /// The window goes back to its size at the end.
    pub(super) enlarged: bool,
    pub(super) viewport: Rc<Cell<Bounds<Pixels>>>,
    _clock: Task<()>,
}

impl Stage {
    pub(super) fn slide(&self) -> &Slide {
        &self.slides[self.index]
    }

    /// What is talked about right now.
    pub(super) fn current(&self) -> Option<TopicId> {
        let slide = self.slide();
        let step = self.step.checked_sub(1);
        step.map(|step| slide.steps[step]).or(slide.topic)
    }

    /// How bright a topic should be at a step of a slide.
    pub(super) fn goal(&self, at: (usize, usize), id: TopicId, settings: Settings) -> f32 {
        let (slide, step) = (&self.slides[at.0], at.1);
        let is_diagram = slide.topic.is_none() && !slide.steps.is_empty();
        if slide.topic == Some(id) || slide.steps.is_empty() && slide.topic.is_none() {
            return 1.;
        }
        let place = slide.steps.iter().position(|step| *step == id);
        match place {
            _ if is_diagram && step == 0 => 1.,
            // Groups of a diagram.
            None if is_diagram => PAST,
            None => ASIDE,
            Some(_) if settings.reveal == Reveal::All => 1.,
            Some(place) if place + 1 == step => 1.,
            Some(place) if place < step => PAST,
            Some(_) if is_diagram || settings.movement == Movement::Flight => DIMMED,
            Some(_) if settings.reveal == Reveal::Hidden => 0.,
            Some(_) => DIMMED,
        }
    }

    /// How far the way to this slide is done, from 0 to 1.
    fn travelled(&self, now: Instant) -> f32 {
        ((now - self.set_off).as_secs_f32() / TRAVEL).min(1.)
    }

    /// How visible the slide itself is while the one before goes away.
    pub(super) fn arrival(&self) -> f32 {
        match self.leaving {
            Some(_) => ((self.travelled(self.drawn_at) - 0.15) / 0.5).clamp(0., 1.),
            None => 1.,
        }
    }

    /// The camera and the visibility of the slide before.
    pub(super) fn departure(&self) -> Option<(&Leaving, Camera, f32)> {
        let leaving = self.leaving.as_ref()?;
        let t = self.travelled(self.drawn_at);
        Some((leaving, leaving.way.at(ease(t)), (1. - t / 0.7).max(0.)))
    }

    pub(super) fn shows_controls(&self) -> bool {
        self.panel.is_some() || self.is_on_bar || self.pointer_moved.elapsed().as_secs_f32() < REST
    }

    /// Where going on leads to.
    pub(super) fn upcoming(&self, settings: Settings) -> Option<(usize, usize)> {
        if self.step < self.last_step(settings) {
            Some((self.index, self.step + 1))
        } else {
            let next = self.index + 1;
            (next < self.slides.len()).then_some((next, 0))
        }
    }

    /// What lines are drawn on. All slides of a flight are the same map.
    pub(super) fn page(&self, topic: Option<TopicId>, shot: &Shot, settings: Settings) -> Page {
        Page {
            topic: topic.filter(|_| settings.movement == Movement::Slides),
            area: shot.layout.bounds(),
        }
    }

    pub(super) fn current_page(&self, settings: Settings) -> Page {
        self.page(self.slide().topic, &self.shot, settings)
    }

    /// Whether going on is possible.
    pub(super) fn is_at_end(&self, settings: Settings) -> bool {
        self.upcoming(settings).is_none()
    }

    fn last_step(&self, settings: Settings) -> usize {
        self.steps_of(self.index, settings)
    }

    fn steps_of(&self, index: usize, settings: Settings) -> usize {
        let slide = &self.slides[index];
        let all_at_once = settings.reveal == Reveal::All && slide.topic.is_some();
        if all_at_once { 0 } else { slide.steps.len() }
    }

    /// Goes on by one frame. Returns whether anything still moves.
    fn advance(&mut self, now: Instant, settings: Settings) -> bool {
        let elapsed = (now - self.drawn_at).as_secs_f32().min(0.05);
        self.drawn_at = now;
        let t = self.travelled(now);
        if let Some(way) = self.way {
            self.camera = way.at(ease(t));
        }
        if t >= 1. {
            self.way = None;
            self.leaving = None;
        }
        let mut is_moving = self.way.is_some() || self.leaving.is_some();
        let share = 1. - (-SPEED * elapsed).exp();
        for id in self.shot.layout.order.clone() {
            let goal = self.goal((self.index, self.step), id, settings);
            let light = self.light.entry(id).or_insert(goal);
            if (*light - goal).abs() < 0.005 {
                *light = goal;
            } else {
                *light += (goal - *light) * share;
                is_moving = true;
            }
        }
        if let Some(goal) = self.glow_goal() {
            self.glow = self.glow.lerp(goal, share);
            is_moving |= self.glow.distance(goal) * self.camera.zoom > 0.5;
        }
        if let Some(trail) = &mut self.laser {
            let last = trail.last().copied();
            trail.retain(|(_, at)| (now - *at).as_secs_f32() < TRAIL);
            is_moving |= trail.len() > 1;
            // The dot itself stays.
            if trail.is_empty() {
                trail.extend(last);
            }
        }
        is_moving
    }

    fn glow_goal(&self) -> Option<Point> {
        let node = self.shot.layout.nodes.get(&self.current()?)?;
        Some(node.rect.center())
    }

    /// Where the camera should be for the current step.
    fn view(&self, settings: Settings) -> Camera {
        let layout = &self.shot.layout;
        let viewport = self.viewport.get();
        let slide = self.slide();
        let rect = |id: &TopicId| layout.nodes.get(id).map(|node| node.rect);
        let whole = fitted(layout.bounds(), viewport);
        let Some(topic) = slide.topic else {
            let step = self.step.checked_sub(1).map(|step| slide.steps[step]);
            // Closer to a shape of a diagram, with what is around it.
            return match step.as_ref().and_then(rect) {
                Some(shape) => {
                    let near = fitted(shape.inflate(shape.w * 1.2 + 90., 150.), viewport);
                    let zoom = near.zoom.clamp(whole.zoom, whole.zoom.max(2.2));
                    let share = if zoom > whole.zoom * 1.15 { 1. } else { 0. };
                    Camera {
                        center: whole.center.lerp(near.center, share),
                        zoom: whole.zoom + (zoom - whole.zoom) * share,
                    }
                }
                None => whole,
            };
        };
        if settings.movement == Movement::Slides {
            return whole;
        }
        let topics = std::iter::once(&topic).chain(&slide.steps);
        match Rect::union_all(topics.filter_map(rect)) {
            Some(area) => fitted(area, viewport),
            None => whole,
        }
    }

    fn travel(&mut self, to: Camera) {
        self.set_off = Instant::now();
        self.way = Some(Way {
            from: self.camera,
            to,
        });
        self.moved = false;
    }

    /// The map point and the topic under the pointer.
    pub(super) fn topic_at(&self, at: gpui::Point<Pixels>) -> Option<TopicId> {
        let point = self.camera.to_map(at, self.viewport.get());
        self.shot.layout.topic_at(point)
    }

    /// The slide that a click on this topic leads to.
    fn slide_behind(&self, id: TopicId) -> Option<usize> {
        let slides = self.slides.iter();
        let found = slides.enumerate().find(|(_, s)| s.topic == Some(id));
        found.map(|(index, _)| index).filter(|i| *i != self.index)
    }

    pub(super) fn leads_on(&self, at: gpui::Point<Pixels>) -> bool {
        let topic = self.topic_at(at);
        topic.and_then(|id| self.slide_behind(id)).is_some()
    }
}

impl Way {
    fn at(self, t: f32) -> Camera {
        let (from, to) = (self.from, self.to);
        // Farther away in the middle of a long way, like a plane.
        let distance = from.center.distance(to.center) * from.zoom.min(to.zoom);
        let height = (distance / 1600.).min(0.7) * (t * std::f32::consts::PI).sin();
        Camera {
            center: from.center.lerp(to.center, t),
            zoom: from.zoom * (to.zoom / from.zoom).powf(t) * (-height).exp(),
        }
    }
}

fn ease(t: f32) -> f32 {
    if t < 0.5 {
        4. * t * t * t
    } else {
        1. - (2. - 2. * t).powi(3) / 2.
    }
}

/// Shows an area with some air around it, larger than the editor would.
pub(super) fn fitted(area: Rect, viewport: Bounds<Pixels>) -> Camera {
    let (w, h) = (
        f32::from(viewport.size.width).max(50.),
        f32::from(viewport.size.height).max(50.),
    );
    let zoom = (w * 0.84 / area.w.max(1.)).min(h * 0.76 / area.h.max(1.));
    Camera {
        center: area.center(),
        zoom: zoom.clamp(0.02, (h / 260.).max(1.)),
    }
}

/// A camera that shows `here` where the other camera shows `there`.
fn matching(camera: Camera, there: Rect, here: Rect) -> Camera {
    let zoom = camera.zoom * there.h / here.h.max(1.);
    let (from, to) = (there.center(), here.center());
    let share = camera.zoom / zoom;
    Camera {
        center: to.offset(
            (camera.center.x - from.x) * share,
            (camera.center.y - from.y) * share,
        ),
        zoom,
    }
}

impl Editor {
    /// The theme of the stage.
    pub(super) fn stage_theme(&self) -> &Theme {
        match self.stage_settings.look {
            Look::Black => &LOOKS[0],
            Look::Midnight => &LOOKS[1],
            Look::Light => &LOOKS[2],
            Look::Map => self.theme(),
        }
    }

    /// Draws a slide the way the settings say.
    pub(super) fn shoot(&self, slide: &Slide, viewport: Bounds<Pixels>) -> Shot {
        let settings = self.stage_settings;
        let theme = self.stage_theme();
        let restyle = settings.look != Look::Map;
        let mut sheet: Sheet = deck::on_stage(self.current(), slide, restyle);
        let (w, h) = (viewport.size.width, viewport.size.height);
        let layout = match settings.arrangement {
            Arrangement::Best if slide.topic.is_some() => {
                let aspect = f32::from(w).max(1.) / f32::from(h).max(1.);
                deck::arrange(&mut sheet, theme, aspect)
            }
            Arrangement::As(structure) if slide.topic.is_some() => {
                sheet.structure = structure;
                Layout::compute(&sheet, theme, None)
            }
            _ => Layout::compute(&sheet, theme, None),
        };
        let mut scene = Scene::build(&sheet, theme, &layout);
        if slide.topic.is_some() {
            deck::align_lines(&sheet, &mut scene);
        }
        Shot { layout, scene }
    }

    /// In flight, all slides are places on the same map.
    fn shoot_for(&self, slide: &Slide, viewport: Bounds<Pixels>) -> Shot {
        match self.stage_settings.movement {
            Movement::Slides => self.shoot(slide, viewport),
            Movement::Flight => {
                let map = Slide {
                    topic: None,
                    steps: Vec::new(),
                };
                self.shoot(&map, viewport)
            }
        }
    }

    pub(super) fn present(
        &mut self,
        from_selection: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dialog = None;
        self.menu = None;
        self.title_edit = None;
        self.connecting = None;
        self.timeline = None;
        self.board = None;
        let slides = deck::slides(self.current());
        let start = self.primary().filter(|_| from_selection);
        let (index, step) = start
            .and_then(|id| deck::position(&slides, id))
            .unwrap_or_default();
        // Until the size of the stage is known.
        let viewport = Rc::new(Cell::new(Bounds::new(
            gpui::Point::default(),
            window.viewport_size(),
        )));
        let shot = Rc::new(self.shoot_for(&slides[index], viewport.get()));
        let now = Instant::now();
        let has_presenter = self.stage_settings.presenter_view && presenter::IS_POSSIBLE;
        let enlarged = self.stage_settings.full_screen && !has_presenter && !window.is_fullscreen();
        if enlarged {
            toggle_full_screen(window);
        }
        let mut stage = Stage {
            slides,
            index,
            step: 0,
            shot,
            leaving: None,
            way: None,
            set_off: now,
            camera: Camera::default(),
            moved: false,
            light: HashMap::new(),
            glow: Point::default(),
            drawn_at: now,
            began: now,
            playing: None,
            is_black: false,
            shows_notes: false,
            panel: None,
            laser: None,
            pen: None,
            ink: Ink::default(),
            pointer_moved: now,
            is_on_bar: false,
            screen: None,
            next: None,
            enlarged,
            viewport,
            _clock: Self::stage_clock(cx),
        };
        stage.step = step.min(stage.last_step(self.stage_settings));
        // Comes closer from a little farther away.
        let view = stage.view(self.stage_settings);
        let zoom = view.zoom * 0.8;
        stage.camera = Camera { zoom, ..view };
        stage.glow = stage.glow_goal().unwrap_or_default();
        stage.travel(view);
        self.stage = Some(stage);
        if has_presenter {
            self.open_audience(window, cx);
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    /// Moves the clock on, and hides controls that are not used.
    fn stage_clock(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                let timer = cx.background_executor().timer(Duration::from_millis(500));
                timer.await;
                let ticked = this.update(cx, |this, cx| this.stage_tick(Instant::now(), cx));
                if ticked.is_err() {
                    return;
                }
            }
        })
    }

    pub(super) fn stage_tick(&mut self, now: Instant, cx: &mut Context<Self>) {
        let settings = self.stage_settings;
        let Some(stage) = &mut self.stage else { return };
        let is_due = |since: Instant| (now - since).as_secs() >= u64::from(settings.seconds);
        // Nothing goes on while the audience cannot see it.
        let waits = stage.is_black || stage.panel.is_some();
        if stage.playing.is_some() && waits {
            stage.playing = Some(now);
        } else if stage.playing.is_some_and(is_due) {
            stage.playing = (!stage.is_at_end(settings)).then_some(now);
            self.stage_next(cx);
        }
        cx.notify();
    }

    pub(super) fn end_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(stage) = self.stage.take() else {
            return;
        };
        if stage.enlarged && window.is_fullscreen() {
            toggle_full_screen(window);
        }
        if let Some(screen) = stage.screen.as_ref() {
            screen.close(cx);
        }
        window.focus(&self.focus_handle, cx);
        // A topic in a closed branch cannot be shown without a change.
        let current = stage.current();
        if let Some(id) = current.filter(|id| self.layout.nodes.contains_key(id)) {
            self.select_topic(id, cx);
        }
        cx.notify();
    }

    /// The map or the settings changed.
    pub(super) fn restage(&mut self) {
        let Some(stage) = &self.stage else { return };
        let settings = self.stage_settings;
        let slides = deck::slides(self.current());
        let topic = stage.slide().topic;
        let current = stage.current().filter(|_| stage.step > 0);
        let same = slides.iter().position(|slide| slide.topic == topic);
        let index = same.unwrap_or(stage.index.min(slides.len() - 1));
        let shot = Rc::new(self.shoot_for(&slides[index], stage.viewport.get()));
        let Some(stage) = &mut self.stage else { return };
        let steps = &slides[index].steps;
        let place = current.and_then(|id| steps.iter().position(|step| *step == id));
        stage.step = place.map_or(stage.step.min(steps.len()), |place| place + 1);
        stage.slides = slides;
        stage.index = index;
        stage.step = stage.step.min(stage.last_step(settings));
        stage.shot = shot;
        stage.leaving = None;
        stage.next = None;
        let view = stage.view(settings);
        stage.travel(view);
    }

    /// The window has another size.
    pub(super) fn stage_resized(&mut self, cx: &mut Context<Self>) {
        self.restage();
        if let Some(stage) = &mut self.stage {
            let view = stage.view(self.stage_settings);
            stage.camera = view;
            stage.travel(view);
        }
        cx.notify();
    }

    pub(super) fn change_stage(
        &mut self,
        change: impl FnOnce(&mut Settings),
        cx: &mut Context<Self>,
    ) {
        change(&mut self.stage_settings);
        self.schedule_autosave(cx);
        self.restage();
        cx.notify();
    }

    // ---- going on ------------------------------------------------------

    pub(super) fn stage_next(&mut self, cx: &mut Context<Self>) {
        let settings = self.stage_settings;
        let stage = self.stage.as_ref();
        if let Some((index, step)) = stage.and_then(|stage| stage.upcoming(settings)) {
            self.show_step(index, step, cx);
        }
    }

    fn stage_back(&mut self, cx: &mut Context<Self>) {
        let settings = self.stage_settings;
        let Some(stage) = &self.stage else { return };
        if let Some(step) = stage.step.checked_sub(1) {
            self.show_step(stage.index, step, cx);
        } else if let Some(index) = stage.index.checked_sub(1) {
            self.show_step(index, stage.steps_of(index, settings), cx);
        }
    }

    /// By whole slides.
    pub(super) fn turn(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(stage) = &self.stage else { return };
        let index = if on {
            stage.index + 1
        } else if stage.step > 0 {
            stage.index
        } else {
            stage.index.saturating_sub(1)
        };
        self.show_step(index, 0, cx);
    }

    pub(super) fn show_step(&mut self, index: usize, step: usize, cx: &mut Context<Self>) {
        let settings = self.stage_settings;
        let Some(stage) = &self.stage else { return };
        let index = index.min(stage.slides.len() - 1);
        let is_other = index != stage.index;
        let needs_shot = is_other && settings.movement == Movement::Slides;
        let shot = needs_shot.then(|| self.shoot(&stage.slides[index], stage.viewport.get()));
        let Some(stage) = &mut self.stage else { return };
        let before = (stage.index, stage.slide().topic);
        stage.index = index;
        stage.step = step;
        stage.is_black = false;
        stage.playing = stage.playing.map(|_| Instant::now());
        match shot {
            Some(shot) => stage.replace(Rc::new(shot), before, settings),
            None => {
                let view = stage.view(settings);
                if is_other || view != stage.camera || stage.moved {
                    stage.travel(view);
                }
            }
        }
        cx.notify();
    }

    // ---- input ---------------------------------------------------------

    /// Navigation keys turn pages while presenting. Everything else would
    /// change the map unseen.
    pub(super) fn run_on_stage(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = self.stage_settings;
        let Some(stage) = &mut self.stage else { return };
        let in_overview = stage.panel == Some(Panel::Overview);
        match command {
            Command::EditTitle | Command::AddSibling if stage.panel.is_some() => {
                stage.panel = None;
            }
            Command::Cancel if stage.panel.is_some() => stage.panel = None,
            Command::Cancel if stage.pen.is_some() => stage.pen = None,
            Command::Undo => {
                let page = stage.current_page(settings);
                stage.ink.undo(page);
            }
            Command::Cancel if stage.is_black => stage.is_black = false,
            Command::Cancel | Command::Present | Command::PresentHere => {
                return self.end_stage(window, cx);
            }
            Command::Right | Command::Down if in_overview => self.turn(true, cx),
            Command::Left | Command::Up if in_overview => self.turn(false, cx),
            Command::Right | Command::Down | Command::EditTitle | Command::AddSibling => {
                self.stage_next(cx)
            }
            Command::Left | Command::Up | Command::Delete => self.stage_back(cx),
            Command::MoveRight => self.turn(true, cx),
            Command::MoveLeft => self.turn(false, cx),
            Command::GoToRoot => self.show_step(0, 0, cx),
            Command::ZoomIn => stage.zoom_at(stage.viewport.get().center(), 1.25),
            Command::ZoomOut => stage.zoom_at(stage.viewport.get().center(), 0.8),
            Command::ZoomReset | Command::Fit => {
                let view = stage.view(settings);
                stage.travel(view);
            }
            Command::NextSheet | Command::PreviousSheet => {
                self.run_sheet_command(command, cx);
                self.restage();
                self.show_step(0, 0, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Keys that have no meaning in the editor, and those of remote controls.
    pub(super) fn stage_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(stage) = &mut self.stage else { return };
        match event.keystroke.key.as_str() {
            "pagedown" => self.stage_next(cx),
            "pageup" => self.stage_back(cx),
            "end" => self.show_step(usize::MAX, 0, cx),
            "b" | "." => stage.is_black = !stage.is_black,
            "l" => stage.toggle_laser(window.mouse_position()),
            "d" => stage.toggle_pen(),
            "e" => self.erase_ink(),
            "v" => self.toggle_presenter_view(window, cx),
            "n" => stage.shows_notes = !stage.shows_notes,
            "o" => stage.toggle_panel(Panel::Overview),
            "," => stage.toggle_panel(Panel::Settings),
            "p" => stage.toggle_playing(),
            "f" => self.toggle_stage_full_screen(window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn erase_ink(&mut self) {
        let settings = self.stage_settings;
        if let Some(stage) = &mut self.stage {
            let page = stage.current_page(settings);
            stage.ink.erase(page);
        }
    }

    pub(super) fn stage_clicked(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(stage) = &mut self.stage else { return };
        if stage.panel.take().is_some() {
            return cx.notify();
        }
        let topic = stage.topic_at(at).filter(|_| !stage.is_black);
        match topic.and_then(|id| stage.slide_behind(id)) {
            Some(index) => self.show_step(index, 0, cx),
            None => self.stage_next(cx),
        }
    }
}

impl Stage {
    /// Shows another slide, and lets the one before go.
    fn replace(&mut self, shot: Rc<Shot>, before: (usize, Option<TopicId>), settings: Settings) {
        let old = std::mem::replace(&mut self.shot, shot);
        let new_topic = self.slide().topic;
        let view = self.view(settings);
        let place = |shot: &Shot, id: TopicId| shot.layout.nodes.get(&id).map(|node| node.rect);
        // The topic of either slide, which the other one may show too.
        let mut shared = [new_topic, before.1].into_iter().flatten();
        let shared = shared.find_map(|id| Some((id, place(&old, id)?, place(&self.shot, id)?)));
        let (goes_to, comes_from) = match shared {
            Some((_, there, here)) => (
                matching(view, here, there),
                matching(self.camera, there, here),
            ),
            None => {
                let sign = if self.index > before.0 { 1. } else { -1. };
                let width = f32::from(self.viewport.get().size.width);
                let aside = |camera: Camera, by: f32| Camera {
                    center: camera.center.offset(by * width / camera.zoom, 0.),
                    ..camera
                };
                (aside(self.camera, sign * 0.6), aside(view, -sign * 0.6))
            }
        };
        self.leaving = Some(Leaving {
            shot: old,
            shared: shared.map(|(id, ..)| id),
            topic: before.1,
            way: Way {
                from: self.camera,
                to: goes_to,
            },
        });
        self.camera = comes_from;
        self.travel(view);
        self.light
            .retain(|id, _| shared.is_some_and(|s| s.0 == *id));
        if let Some(glow) = self.glow_goal() {
            self.glow = glow;
        }
    }

    pub(super) fn zoom_at(&mut self, at: gpui::Point<Pixels>, factor: f32) {
        let viewport = self.viewport.get();
        let anchor = self.camera.to_map(at, viewport);
        self.camera.zoom = (self.camera.zoom * factor).clamp(0.02, 30.);
        let moved = self.camera.to_map(at, viewport);
        let (dx, dy) = (anchor.x - moved.x, anchor.y - moved.y);
        self.camera.center = self.camera.center.offset(dx, dy);
        self.way = None;
        self.moved = true;
    }

    pub(super) fn pan(&mut self, by: gpui::Point<Pixels>) {
        let zoom = self.camera.zoom;
        let (dx, dy) = (f32::from(by.x) / zoom, f32::from(by.y) / zoom);
        self.camera.center = self.camera.center.offset(-dx, -dy);
        self.way = None;
        self.moved = true;
    }

    /// Takes the position of the pointer in the main window.
    pub(super) fn toggle_laser(&mut self, at: gpui::Point<Pixels>) {
        let at = self.on_slide(at);
        self.pen = None;
        self.laser = match self.laser {
            Some(_) => None,
            None => Some(vec![(at, Instant::now())]),
        };
    }

    pub(super) fn toggle_pen(&mut self) {
        self.laser = None;
        self.ink.end();
        self.pen = match self.pen {
            Some(_) => None,
            None => Some(0),
        };
    }

    /// Begins a line. Returns whether there is a pen.
    pub(super) fn press_pen(&mut self, at: gpui::Point<Pixels>, settings: Settings) -> bool {
        let Some(color) = self.pen.filter(|_| self.panel.is_none()) else {
            return false;
        };
        let page = self.current_page(settings);
        let at = self.camera.to_map(at, self.viewport.get());
        self.ink.begin(page, color, 4. / self.camera.zoom, at);
        true
    }

    /// From the main window to the window of the audience, if there is one.
    pub(super) fn on_slide(&self, at: gpui::Point<Pixels>) -> gpui::Point<Pixels> {
        match &self.screen {
            Some(screen) => presenter::carry(at, screen.picture.get(), self.viewport.get()),
            None => at,
        }
    }

    pub(super) fn toggle_playing(&mut self) {
        self.playing = match self.playing {
            Some(_) => None,
            None => Some(Instant::now()),
        };
    }

    pub(super) fn toggle_panel(&mut self, panel: Panel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
    }

    /// Returns whether the pointer has to be drawn anew.
    pub(super) fn pointer(&mut self, at: gpui::Point<Pixels>) -> bool {
        let was_hidden = !self.shows_controls();
        let now = Instant::now();
        self.pointer_moved = now;
        let draws = self.ink.extend(self.camera.to_map(at, self.viewport.get()));
        if let Some(trail) = &mut self.laser {
            trail.push((at, now));
        }
        was_hidden || draws || self.laser.is_some()
    }

    /// Called for every frame. Returns whether there should be another one.
    pub(super) fn frame(&mut self, settings: Settings) -> bool {
        let has_size = self.viewport.get().size.width > px(1.);
        self.advance(Instant::now(), settings) && has_size
    }

    #[cfg(test)]
    pub(super) fn arrive(&mut self, settings: Settings) {
        self.set_off -= Duration::from_secs(5);
        self.light.clear();
        self.advance(Instant::now(), settings);
    }
}
