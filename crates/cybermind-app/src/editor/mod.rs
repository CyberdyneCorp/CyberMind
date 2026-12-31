//! The editor: document, selection and view state, and what commands do.

mod assistant;
mod book;
mod camera;
mod canvas;
mod clipboard;
mod diagram;
#[cfg(test)]
mod diagram_tests;
mod dialogs;
mod drag;
mod files;
mod ink;
mod inspector;
mod kanban;
#[cfg(test)]
mod kanban_tests;
mod links;
mod notes;
mod panels;
mod people;
mod pictures;
mod presenter;
mod rearrange;
mod remote;
mod rows;
mod sequence;
#[cfg(test)]
mod sequence_tests;
mod share_dialog;
mod sharing;
#[cfg(test)]
mod sharing_tests;
mod stage;
#[cfg(test)]
mod stage_tests;
mod stage_view;
#[cfg(test)]
mod tests;
mod themes;
mod timeline;
mod update;

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use cybermind_agent::Model;
use cybermind_core::diagram::{Kind, Message, Part, Row, step};
use cybermind_core::export::Format;
use cybermind_core::math;
use cybermind_core::{
    Content, Document, Layout, Point, Rect, Scene, Shape, Sheet, Theme, TopicId, TopicStyle,
    TopicTree,
};
use gpui::prelude::*;
use gpui::{
    Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Subscription, Task,
    UniformListScrollHandle, Window,
};
use web_time::Instant;

use crate::commands::{Command, Run};
use crate::text_input::{InputEvent, Mode, TextInput};
use crate::ui::Palette;
use assistant::Assistant;
use book::Book;
use camera::Camera;
use clipboard::Copied;
use dialogs::Dialog;
use drag::Drag;
pub use files::Session;
use inspector::Tab;
use kanban::BoardView;
use pictures::Images;
use remote::Pending;
use sharing::Sharing;
use stage::Stage;
use timeline::Timeline;
use update::Updates;

/// Start of the merge key while a topic that was just added gets its title.
const NEW_TOPIC: &str = "new:";

/// What the inspector and the delete command act on.
#[derive(Clone, Debug, Default, PartialEq)]
enum Selection {
    #[default]
    None,
    /// The last topic is the primary one.
    Topics(Vec<TopicId>),
    Relationship(usize),
    /// Parent topic and index in its boundary list.
    Boundary(TopicId, usize),
    /// Topic and index in its list of callouts.
    Callout(TopicId, usize),
    /// Shape and index in its list of attributes or members.
    Row(TopicId, usize),
}

impl Selection {
    /// Forgets topics that are not on the sheet. Returns whether anything is
    /// left.
    fn keep_existing(&mut self, sheet: &Sheet) -> bool {
        let content = |id: &TopicId| sheet.get(*id).map(|topic| &topic.content);
        match self {
            Selection::None => true,
            Selection::Topics(ids) => {
                ids.retain(|id| sheet.get(*id).is_some());
                !ids.is_empty()
            }
            Selection::Relationship(index) => *index < sheet.relationships.len(),
            Selection::Boundary(id, index) => sheet
                .get(*id)
                .is_some_and(|topic| *index < topic.boundaries.len()),
            Selection::Callout(id, index) => {
                content(id).is_some_and(|content| *index < content.callouts.len())
            }
            Selection::Row(id, index) => {
                content(id).is_some_and(|content| *index < content.rows.len())
            }
        }
    }
}

/// Which list of commands is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    /// For what is selected.
    Selection,
    /// Kinds of new sheets.
    Sheets,
}

/// What a click on a second topic adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Connect {
    /// A relationship line.
    Line,
    /// A link that leads from one to the other.
    Link,
}

struct TitleEdit {
    id: TopicId,
    input: Entity<TextInput>,
    /// Title before editing, for Escape.
    original: String,
    /// Typing and the creation of the topic undo as one step.
    merge_key: String,
    /// Dollar signs were added for an equation, which may still be missing.
    equation: bool,
    _events: Subscription,
}

/// Text fields that stay alive for the whole session.
struct Fields {
    note: Entity<TextInput>,
    link: Entity<TextInput>,
    labels: Entity<TextInput>,
    /// Text of the selected relationship, boundary, callout or row.
    caption: Entity<TextInput>,
    stereotype: Entity<TextInput>,
    /// Numbers at the ends of a relation between classes.
    line_start: Entity<TextInput>,
    line_end: Entity<TextInput>,
    start: Entity<TextInput>,
    due: Entity<TextInput>,
    theme_name: Entity<TextInput>,
    color: Entity<TextInput>,
    sheet_title: Entity<TextInput>,
    query: Entity<TextInput>,
    question: Entity<TextInput>,
    /// API key of the assistant, until it is accepted.
    key: Entity<TextInput>,
    /// Whom to invite to a shared map.
    address: Entity<TextInput>,
    /// Link to a shared map.
    map_link: Entity<TextInput>,
}

pub struct Editor {
    history: Book,
    sheet: usize,
    file_name: String,
    path: Option<PathBuf>,
    unsaved: bool,

    selection: Selection,
    /// Show only this branch.
    focus: Option<TopicId>,
    title_edit: Option<TitleEdit>,
    /// The kind of sheet that the menu bar is for.
    menus_for: Option<Kind>,
    /// What the Alt key is called on this system.
    alt_key: &'static str,
    /// Waiting for a click on the topic to connect this one to.
    connecting: Option<(Connect, TopicId)>,
    drag: Drag,
    hovered: Option<TopicId>,
    /// The lifeline under the pointer, and where on it a message would begin.
    lifeline: Option<(TopicId, Point)>,
    clipboard: Option<Copied>,
    style_clipboard: Option<TopicStyle>,

    layout: Rc<Layout>,
    /// The sheet as it will be when dragged topics are dropped, while `layout`
    /// shows it.
    preview: Option<Sheet>,
    /// Where topics are drawn right now while they glide to `layout`.
    shown: HashMap<TopicId, Rect>,
    scene: Option<Rc<Scene>>,
    images: Images,
    camera: Camera,
    camera_goal: Option<Camera>,
    /// Fit the map once the size of the canvas is known.
    fit_pending: bool,
    /// The view shows the whole map and should keep doing so when it is resized.
    fitted: bool,
    animated_at: Option<Instant>,
    viewport: Rc<Cell<Bounds<Pixels>>>,

    fields: Fields,
    renaming_sheet: Option<usize>,
    tab: Tab,
    /// Shown instead of the map.
    timeline: Option<Timeline>,
    /// Also instead of the map; never together with the timeline.
    board: Option<BoardView>,
    /// Themes the user made, for all maps.
    themes: Vec<Theme>,
    theme_part: themes::Part,
    show_outline: bool,
    show_inspector: bool,
    show_minimap: bool,
    zen: bool,
    /// Shown instead of everything else while presenting.
    stage: Option<Stage>,
    stage_settings: stage::Settings,
    dialog: Option<Dialog>,
    menu: Option<(gpui::Point<Pixels>, Menu)>,
    message: Option<String>,
    assistant: Assistant,
    pending: Option<Pending>,
    updates: Updates,
    sharing: Sharing,
    /// An unsaved map and the file that was opened in its place.
    replaced: Option<(Document, Document)>,
    /// Answers assistants in other programs while it exists.
    live: Option<Task<()>>,
    /// How often an assistant started to change the map.
    remote_steps: usize,
    outline_scroll: UniformListScrollHandle,

    focus_handle: FocusHandle,
    autosave: Option<Task<()>>,
    /// The timer of `autosave` is running.
    autosave_due: bool,
    message_timer: Option<Task<()>>,
    /// Makes room for dragged topics.
    drop_timer: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Editor {
    pub fn new(session: Option<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let document = session
            .as_ref()
            .and_then(|s| Document::from_json(&s.document).ok())
            .unwrap_or_else(files::first_map);
        let session = session.unwrap_or_default();
        Self::with_document(document, session, window, cx)
    }

    fn with_document(
        document: Document,
        session: Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut field = |mode, hint: &'static str| cx.new(|cx| TextInput::new(mode, hint, cx));
        let fields = Fields {
            note: field(Mode::Text, "Write a note…"),
            link: field(Mode::Line, "https://"),
            labels: field(Mode::Line, "Labels, separated by commas"),
            caption: field(Mode::Title, "Title"),
            stereotype: field(Mode::Line, "interface, abstract, …"),
            line_start: field(Mode::Line, "1"),
            line_end: field(Mode::Line, "0..*"),
            start: field(Mode::Line, "2026-01-31"),
            due: field(Mode::Line, "2026-01-31"),
            theme_name: field(Mode::Line, "Name of the theme"),
            color: field(Mode::Line, "#rrggbb"),
            sheet_title: field(Mode::Line, "Sheet name"),
            query: field(Mode::Line, "Type to search…"),
            question: field(Mode::Title, "Ask about the map, or for a change…"),
            key: field(Mode::Line, "sk-ant-…"),
            address: field(Mode::Line, "name@example.org"),
            map_link: field(Mode::Line, "Link to a map, or an invitation"),
        };
        fields.key.update(cx, |field, _| field.masked = true);
        let subscriptions = vec![
            cx.subscribe_in(&fields.note, window, Self::note_changed),
            cx.subscribe_in(&fields.link, window, Self::link_changed),
            cx.subscribe_in(&fields.labels, window, Self::labels_changed),
            cx.subscribe_in(&fields.caption, window, Self::caption_changed),
            cx.subscribe_in(&fields.stereotype, window, Self::stereotype_changed),
            cx.subscribe_in(&fields.line_start, window, Self::line_end_changed),
            cx.subscribe_in(&fields.line_end, window, Self::line_end_changed),
            cx.subscribe_in(&fields.start, window, Self::date_changed),
            cx.subscribe_in(&fields.due, window, Self::date_changed),
            cx.subscribe_in(&fields.theme_name, window, Self::theme_name_changed),
            cx.subscribe_in(&fields.color, window, Self::color_changed),
            cx.subscribe_in(&fields.sheet_title, window, Self::sheet_title_changed),
            cx.subscribe_in(&fields.query, window, Self::query_changed),
            cx.subscribe_in(&fields.question, window, Self::question_event),
            cx.subscribe_in(&fields.key, window, Self::key_event),
            cx.subscribe_in(&fields.address, window, Self::address_event),
            cx.subscribe_in(&fields.map_link, window, Self::map_link_event),
        ];
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let first = &document.sheets[0];
        let selection = if first.is_diagram() {
            Selection::None
        } else {
            Selection::Topics(vec![first.root])
        };
        let mut editor = Editor {
            history: Book::new(document),
            sheet: 0,
            file_name: session.file_name,
            path: session.path,
            unsaved: session.unsaved,
            selection,
            focus: None,
            title_edit: None,
            menus_for: None,
            alt_key: crate::ui::alt_key(cx),
            connecting: None,
            drag: Drag::None,
            hovered: None,
            lifeline: None,
            clipboard: None,
            style_clipboard: None,
            layout: Rc::default(),
            preview: None,
            shown: HashMap::new(),
            scene: None,
            images: Images::default(),
            camera: Camera::default(),
            camera_goal: None,
            fit_pending: true,
            fitted: true,
            animated_at: None,
            viewport: Rc::default(),
            fields,
            renaming_sheet: None,
            tab: Tab::Style,
            timeline: None,
            board: None,
            themes: session.themes,
            theme_part: themes::Part::default(),
            show_outline: false,
            show_inspector: true,
            show_minimap: true,
            zen: false,
            stage: None,
            stage_settings: session.stage,
            dialog: None,
            menu: None,
            message: None,
            assistant: Assistant::new(Model::by_id(&session.model)),
            pending: None,
            updates: Updates::new(!session.skip_updates),
            sharing: Sharing::new(session.recent),
            replaced: None,
            live: None,
            remote_steps: 0,
            outline_scroll: UniformListScrollHandle::new(),
            focus_handle,
            autosave: None,
            autosave_due: false,
            message_timer: None,
            drop_timer: None,
            _subscriptions: subscriptions,
        };
        if let Some(shared) = session.shared {
            editor.restore_shared(shared, cx);
        }
        editor.relayout(false);
        if session.live && !cfg!(test) {
            editor.set_live(true, cx);
        }
        if editor.updates.automatic && !cfg!(test) {
            editor.check_for_updates(false, cx);
        }
        if let Some(link) = crate::platform::opened_link().filter(|_| !cfg!(test)) {
            editor.offer_link(&link, cx);
        }
        editor
    }

    // ---- reading -------------------------------------------------------

    fn current(&self) -> &Sheet {
        &self.history.document().sheets[self.sheet]
    }

    fn theme(&self) -> &Theme {
        self.current().look()
    }

    fn palette(&self) -> Palette {
        Palette::new(self.theme())
    }

    fn topics(&self) -> &[TopicId] {
        match &self.selection {
            Selection::Topics(ids) => ids,
            _ => &[],
        }
    }

    fn primary(&self) -> Option<TopicId> {
        self.topics().last().copied()
    }

    fn is_selected(&self, id: TopicId) -> bool {
        self.topics().contains(&id)
    }

    // ---- changing the document -----------------------------------------

    /// Runs an edit on the current sheet as one undo step.
    fn edit<R>(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Sheet) -> R) -> R {
        let index = self.sheet;
        self.edit_document(cx, |document| change(&mut document.sheets[index]))
            .0
    }

    /// Runs an edit on the whole document as one undo step. Returns whether
    /// anything changed: shared maps can refuse it.
    fn edit_document<R>(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Document) -> R,
    ) -> (R, bool) {
        let (result, changed) = self.history.change(change);
        self.edited(changed, cx);
        (result, changed)
    }

    fn edited(&mut self, changed: bool, cx: &mut Context<Self>) {
        if changed {
            self.document_changed(cx);
        } else {
            self.tell_refusal(cx);
        }
    }

    /// Says why a shared map did not take a change.
    fn tell_refusal(&mut self, cx: &mut Context<Self>) {
        let live = self.history.shared_mut();
        if let Some(problem) = live.and_then(|live| live.take_problem()) {
            self.show_message(problem, cx);
            // They still have what was typed.
            self.sync_fields(cx);
        }
    }

    /// Why the map cannot be changed.
    fn locked(&self) -> Option<&'static str> {
        self.history.shared()?.locked()
    }

    /// Like `edit`, but repeated calls with the same key undo together.
    fn edit_merged<R>(
        &mut self,
        key: &str,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Sheet) -> R,
    ) -> R {
        let index = self.sheet;
        let edit = |d: &mut Document| change(&mut d.sheets[index]);
        let (result, changed) = self.history.change_merged(key, edit);
        self.edited(changed, cx);
        result
    }

    /// Changes the content of all selected topics.
    fn edit_selected(&mut self, cx: &mut Context<Self>, change: impl Fn(&mut Content)) {
        let ids = self.topics().to_vec();
        self.edit(cx, |sheet| {
            for id in ids {
                sheet.edit(id, &change);
            }
        });
    }

    fn document_changed(&mut self, cx: &mut Context<Self>) {
        self.check_pending();
        // The server keeps shared maps.
        self.unsaved = self.history.shared().is_none();
        self.schedule_autosave(cx);
        self.refresh(cx);
        self.tell_others(cx);
    }

    /// Brings everything derived from the document up to date.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.sheet = self.sheet.min(self.history.document().sheets.len() - 1);
        self.drop_stale_references();
        self.relayout(true);
        self.follow_card(cx);
        self.restage();
        self.sync_fields(cx);
        cx.notify();
    }

    /// Undo, deleting and switching sheets can leave ids that are gone.
    fn drop_stale_references(&mut self) {
        let sheet = &self.history.document().sheets[self.sheet];
        let exists = |id: TopicId| sheet.get(id).is_some();
        self.focus = self.focus.filter(|id| exists(*id));
        self.connecting = self.connecting.filter(|(_, id)| exists(*id));
        self.hovered = self.hovered.filter(|id| exists(*id));
        if matches!(&self.drag, Drag::Topics(carried) if !carried.ids.iter().all(|id| exists(*id)))
        {
            self.drag = Drag::None;
        }
        if self
            .title_edit
            .as_ref()
            .is_some_and(|edit| !exists(edit.id))
        {
            self.title_edit = None;
        }
        if !self.selection.keep_existing(sheet) {
            self.selection = Selection::None;
        }
    }

    fn relayout(&mut self, animate: bool) {
        self.preview = None;
        let layout = Layout::compute(self.current(), self.theme(), self.focus);
        self.show_layout(layout, animate);
    }

    fn show_layout(&mut self, layout: Layout, animate: bool) {
        if animate {
            // New topics grow out of their parent, shapes out of the one before.
            for node in layout.iter() {
                if !self.shown.contains_key(&node.id) {
                    let before = if self.in_diagram() {
                        self.previous_shape(node.id)
                    } else {
                        node.parent
                    };
                    let origin = before.and_then(|before| self.shown.get(&before));
                    let start = match origin {
                        Some(parent) => Rect::centered(parent.center(), node.rect.w, node.rect.h),
                        None => node.rect,
                    };
                    self.shown.insert(node.id, start);
                }
            }
            self.shown.retain(|id, _| layout.nodes.contains_key(id));
            self.animated_at.get_or_insert_with(Instant::now);
        } else {
            self.shown = layout.iter().map(|node| (node.id, node.rect)).collect();
        }
        self.layout = Rc::new(layout);
        self.scene = None;
    }

    // ---- selection -----------------------------------------------------

    /// A part that is not there selects nothing: a shared map may have refused
    /// the change that was to add it.
    fn select(&mut self, mut selection: Selection, cx: &mut Context<Self>) {
        if !selection.keep_existing(self.current()) {
            selection = Selection::None;
        }
        if self.selection != selection {
            self.selection = selection;
            self.sync_fields(cx);
            self.tell_others(cx);
        }
        cx.notify();
    }

    fn select_topic(&mut self, id: TopicId, cx: &mut Context<Self>) {
        self.select(Selection::Topics(vec![id]), cx);
        self.scroll_outline_to(id);
        self.bring_into_view(id);
    }

    fn toggle_selected(&mut self, id: TopicId, cx: &mut Context<Self>) {
        let mut ids = self.topics().to_vec();
        if ids.contains(&id) {
            ids.retain(|other| *other != id);
        } else {
            ids.push(id);
        }
        self.select(Selection::Topics(ids), cx);
    }

    /// Moves the selection to the closest topic in a direction.
    fn navigate(&mut self, dx: f32, dy: f32, extend: bool, cx: &mut Context<Self>) {
        let Some(from) = self.primary().and_then(|id| self.layout.nodes.get(&id)) else {
            if let Some(home) = self.home() {
                self.select_topic(home, cx);
            }
            return;
        };
        let sheet = self.current();
        if sheet.is_sequence() {
            if let Some(id) = self.step_towards(from.id, dx, dy) {
                self.reach(id, extend, cx);
            }
            return;
        }
        let center = from.rect.center();
        let related = |id: TopicId| {
            if sheet.is_diagram() {
                let mut lines = sheet.relationships.iter();
                let ends = [(id, from.id), (from.id, id)];
                return lines.any(|line| ends.contains(&(line.from, line.to)));
            }
            let other = &self.layout.nodes[&id];
            other.parent == Some(from.id) || from.parent == Some(id) || other.parent == from.parent
        };
        let closest = self
            .layout
            .iter()
            .filter(|node| node.id != from.id)
            .filter(|node| !(sheet.is_diagram() && sheet.is_group(node.id)))
            .filter_map(|node| {
                // Compare edges, so wide topics do not look far away.
                let to = node.rect.center();
                let along = (to.x - center.x) * dx + (to.y - center.y) * dy;
                let across = (to.x - center.x) * dy + (to.y - center.y) * dx;
                let reach = if dx != 0. {
                    along - (from.rect.w + node.rect.w) / 2.
                } else {
                    along - (from.rect.h + node.rect.h) / 2.
                };
                if along <= 1. || reach < -8. {
                    return None;
                }
                let across = if dx == 0. {
                    (across.abs() - (from.rect.w + node.rect.w) / 2.).max(0.)
                } else {
                    across.abs()
                };
                let mut distance = reach.max(0.) + across * 2.;
                if !related(node.id) {
                    distance = distance * 1.6 + 30.;
                }
                Some((distance, node.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id)) = closest {
            self.reach(id, extend, cx);
        }
    }

    /// Selects a topic, or adds it to the selection.
    fn reach(&mut self, id: TopicId, extend: bool, cx: &mut Context<Self>) {
        if extend {
            let mut ids = self.topics().to_vec();
            ids.retain(|other| *other != id);
            ids.push(id);
            self.select(Selection::Topics(ids), cx);
            self.bring_into_view(id);
        } else {
            self.select_topic(id, cx);
        }
    }

    // ---- editing titles ------------------------------------------------

    fn start_editing(
        &mut self,
        id: TopicId,
        merge_key: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.current();
        if sheet.get(id).is_none() || sheet.is_diagram() && sheet.shape_of(id).is_sign() {
            return;
        }
        if let Some(reason) = self.locked() {
            return self.show_message(reason, cx);
        }
        let original = self.current().content(id).title.clone();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(Mode::Title, "Topic", cx);
            input.set_text(&original, cx);
            input.select_everything(cx);
            input
        });
        window.focus(&input.focus_handle(cx), cx);
        window.request_virtual_keyboard();
        let events = cx.subscribe_in(&input, window, Self::title_event);
        let merge_key = merge_key.unwrap_or_else(|| format!("title:{}", input.entity_id()));
        // Titles are edited on the map, where the topic can be in a closed branch.
        if self.show_map() {
            self.edit_merged(&merge_key, cx, |sheet| sheet.reveal(id));
            self.relayout(true);
            self.select_topic(id, cx);
            self.center_on(id, cx);
        }
        self.title_edit = Some(TitleEdit {
            id,
            input,
            original,
            merge_key,
            equation: false,
            _events: events,
        });
        self.bring_into_view(id);
        cx.notify();
    }

    /// Starts an equation in the title, or turns the selected text into one.
    fn add_equation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.title_edit.is_none()
            && let Some(id) = self.primary()
        {
            self.start_editing(id, None, window, cx);
            if let Some(edit) = &self.title_edit {
                edit.input.update(cx, |input, cx| input.select_end(cx));
            }
        }
        let Some(edit) = &mut self.title_edit else {
            return;
        };
        edit.equation = true;
        let input = edit.input.clone();
        window.focus(&input.focus_handle(cx), cx);
        input.update(cx, |input, cx| {
            // By itself an equation is large, within text it fits the line.
            let alone = input.text().trim().is_empty();
            input.separate(window, cx);
            input.surround(if alone { "$$" } else { "$" }, window, cx);
        });
    }

    /// Takes back dollar signs that nothing was typed between.
    fn drop_empty_equation(&mut self, edit: &TitleEdit, cx: &mut Context<Self>) {
        let title = &self.current().content(edit.id).title;
        let mark = if title.trim() == "$$$$" { "$$$$" } else { "$$" };
        let Some(rest) = title.strip_suffix(mark).filter(|_| edit.equation) else {
            return;
        };
        let pieces = math::pieces(title);
        if matches!(pieces.last(), Some(math::Piece::Text(_))) {
            let rest = rest.trim_end().to_owned();
            self.edit_merged(&edit.merge_key, cx, |sheet| {
                sheet.edit(edit.id, |content| content.title = rest);
            });
        }
    }

    fn title_event(
        &mut self,
        input: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edit) = &self.title_edit else { return };
        let (id, key) = (edit.id, edit.merge_key.clone());
        match event {
            InputEvent::Changed => {
                let text = input.read(cx).text().to_owned();
                self.edit_merged(&key, cx, |sheet| sheet.edit(id, |c| c.title = text));
                self.bring_into_view(id);
            }
            InputEvent::Cancel => {
                let original = edit.original.clone();
                self.edit_merged(&key, cx, |sheet| sheet.edit(id, |c| c.title = original));
                self.finish_editing(window, cx);
            }
            InputEvent::Submit => self.finish_editing(window, cx),
            InputEvent::Tab => {
                self.finish_editing(window, cx);
                self.run(Command::AddChild, window, cx);
            }
            InputEvent::Previous | InputEvent::Next => {}
        }
    }

    /// Leaves the title field and gives the keyboard back to the map. A new
    /// topic that was left empty disappears again.
    fn finish_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        let Some(edit) = self.title_edit.take() else {
            return;
        };
        if self.current().get(edit.id).is_some() {
            self.drop_empty_equation(&edit, cx);
        }
        let untouched = |sheet: &Sheet| {
            let topic = sheet.get(edit.id);
            topic.is_some_and(|t| t.content.title.is_empty())
        };
        if edit.merge_key.starts_with(NEW_TOPIC) && untouched(self.current()) {
            let parent = if self.in_diagram() {
                self.previous_shape(edit.id)
            } else {
                self.current().topic(edit.id).parent
            };
            self.history.undo();
            self.document_changed(cx);
            if let Some(parent) = parent.filter(|id| self.current().get(*id).is_some()) {
                self.select_topic(parent, cx);
            }
        }
        cx.notify();
    }

    /// Adds a topic with `insert` and starts typing its title.
    fn add_and_edit(
        &mut self,
        insert: impl FnOnce(&mut Sheet) -> Option<TopicId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = format!("{NEW_TOPIC}{:?}", Instant::now());
        if let Some(id) = self.edit_merged(&key, cx, insert) {
            self.select_topic(id, cx);
            self.start_editing(id, Some(key), window, cx);
        }
    }

    // ---- commands ------------------------------------------------------

    fn on_run(&mut self, action: &Run, window: &mut Window, cx: &mut Context<Self>) {
        // The menu bar has keys such as Tab, which also work outside of the map.
        if self.dialog.is_some() && !action.0.entry().global {
            return;
        }
        self.run(action.0, window, cx);
    }

    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        if self.stage.is_some() {
            return self.run_on_stage(command, window, cx);
        }
        if let Some(reason) = self.locked().filter(|_| command.changes_map()) {
            return self.show_message(reason, cx);
        }
        if self.run_in_timeline(command, cx) || self.run_in_board(command, cx) {
            return;
        }
        let in_diagram = self.in_diagram();
        let is_sequence = self.current().is_sequence();
        if !command.fits(self.kind()) {
            let here = self.kind().map_or("Mind Map", Kind::name);
            let name = command.name(self.kind());
            return self.show_message(format!("“{name}” does nothing in a {here}"), cx);
        }
        if self.run_on_row(command, window, cx) {
            return cx.notify();
        }
        match command {
            Command::New => self.open_dialog(Dialog::Templates, window, cx),
            Command::Open => self.open_file(window, cx),
            Command::Save => self.save(cx),
            Command::SaveAs => self.save_as(Format::CyberMind, cx),
            Command::Export => self.open_dialog(Dialog::Export, window, cx),
            Command::Share => self.open_share_dialog(window, cx),
            Command::OpenShared => self.open_join_dialog(window, cx),
            Command::CloseShared => self.close_shared(cx),
            Command::CheckForUpdates => self.check_for_updates(true, cx),
            Command::Licences => {
                if let Err(error) = crate::platform::open_licences(cx) {
                    self.show_message(error.to_string(), cx);
                }
            }
            Command::Undo => self.time_travel(Book::undo, window, cx),
            Command::Redo => self.time_travel(Book::redo, window, cx),
            Command::Find => self.open_dialog(Dialog::topics(), window, cx),
            Command::Palette => self.open_dialog(Dialog::commands(), window, cx),
            Command::Shortcuts => self.open_dialog(Dialog::Shortcuts, window, cx),
            Command::Cancel => self.cancel(window, cx),

            Command::Cut | Command::Copy | Command::Paste | Command::Duplicate => {
                self.run_clipboard(command, cx)
            }
            Command::Delete => self.delete_selection(cx),
            Command::DeleteSingle if in_diagram => self.ungroup(cx),
            Command::DeleteSingle => self.delete_single(cx),
            Command::SelectAll => {
                let all = self.layout.order.clone();
                self.select(Selection::Topics(all), cx);
            }
            Command::CopyStyle => {
                let style = self.primary().map(|id| self.current().content(id));
                self.style_clipboard = style.map(|content| content.style.clone());
            }
            Command::PasteStyle => {
                if let Some(style) = self.style_clipboard.clone() {
                    self.edit_selected(cx, |content| content.style = style.clone());
                }
            }
            Command::ResetStyle => {
                self.edit_selected(cx, |content| content.style = TopicStyle::default())
            }

            Command::AddChild | Command::AddSibling | Command::AddFloating if is_sequence => {
                self.add_to_sequence(command, window, cx)
            }
            Command::AddChild | Command::AddSibling | Command::AddFloating if in_diagram => {
                self.add_shape(command, window, cx)
            }
            Command::AddChild
            | Command::AddSibling
            | Command::AddSiblingBefore
            | Command::AddParent
            | Command::AddFloating
            | Command::Summary => self.add_topic(command, window, cx),
            Command::EditTitle => {
                if let Some(id) = self.primary() {
                    self.start_editing(id, None, window, cx);
                }
            }
            Command::EditNote => self.edit_note(window, cx),
            Command::AddImage => self.add_image(cx),
            Command::AddEquation => self.add_equation(window, cx),
            Command::AddCallout => self.add_callout(window, cx),
            Command::LinkTopic => self.connect(Connect::Link, window, cx),
            Command::LinkSheet => self.link_sheet(window, cx),
            Command::AttachFile => self.attach_file(cx),
            Command::OpenLink => self.open_link(cx),
            Command::ToggleTask => self.toggle_task(cx),
            Command::Relationship => self.connect(Connect::Line, window, cx),
            Command::Boundary if is_sequence => self.add_fragment(window, cx),
            Command::Boundary if in_diagram => self.group_shapes(window, cx),
            Command::AddRemark => self.add_remark(window, cx),
            Command::AddActivation => self.add_activation(cx),
            Command::AddBranch if is_sequence => self.add_branch(window, cx),
            // Another way on from the same shape.
            Command::AddBranch => self.add_shape(Command::AddChild, window, cx),
            Command::MoveUp | Command::MoveDown if is_sequence => {
                self.move_steps(command == Command::MoveDown, cx)
            }
            Command::MoveLeft | Command::MoveRight if is_sequence => {
                self.move_aside(command == Command::MoveRight, cx)
            }
            Command::AddLane => self.add_lane(window, cx),
            Command::AddRow => self.add_row(window, cx),
            Command::MoveUp | Command::MoveDown if in_diagram => {
                self.show_message("Select a row to move it", cx)
            }
            Command::TidyUp => self.tidy_up(cx),
            Command::Align(how) => self.align(how, cx),
            Command::CopyMermaid => self.copy_mermaid(cx),
            Command::TurnIntoFlowchart => self.turn_into(Kind::Flowchart, cx),
            Command::TurnIntoConceptMap => self.turn_into(Kind::ConceptMap, cx),
            Command::Boundary => self.add_boundary(cx),
            Command::MoveUp => self.move_among_siblings(-1, cx),
            Command::MoveDown => self.move_among_siblings(1, cx),
            Command::Detach => self.detach_selected(cx),
            Command::ArrangeAutomatically => self.arrange_automatically(cx),
            Command::SortChildren => {
                if let Some(id) = self.primary() {
                    self.edit(cx, |sheet| sheet.sort_children(id));
                }
            }

            Command::ToggleCollapse => self.toggle_collapse(cx),
            Command::CollapseAll => self.edit(cx, |sheet| sheet.collapse_to_level(Some(1))),
            Command::ExpandAll => self.edit(cx, |sheet| sheet.collapse_to_level(None)),
            Command::Up => self.navigate(0., -1., false, cx),
            Command::Down => self.navigate(0., 1., false, cx),
            Command::Left => self.navigate(-1., 0., false, cx),
            Command::Right => self.navigate(1., 0., false, cx),
            Command::ExtendUp => self.navigate(0., -1., true, cx),
            Command::ExtendDown => self.navigate(0., 1., true, cx),
            Command::GoToRoot => {
                if let Some(home) = self.home() {
                    self.select_topic(home, cx);
                    self.center_on(home, cx);
                }
            }

            Command::ZoomIn => self.zoom_by(1.25, cx),
            Command::ZoomOut => self.zoom_by(0.8, cx),
            Command::ZoomReset => self.zoom_by(1. / self.camera.zoom, cx),
            Command::Fit => self.fit(cx),
            Command::FocusBranch => {
                let target = self.primary().filter(|id| Some(*id) != self.focus);
                self.focus_on(target.filter(|id| *id != self.current().root), cx);
            }
            Command::ToggleOutline => self.show_outline = !self.show_outline,
            // There is room for one panel on the right.
            Command::ToggleInspector if self.assistant.open => {
                self.assistant.open = false;
                self.show_inspector = true;
            }
            Command::ToggleInspector => self.show_inspector = !self.show_inspector,
            Command::ToggleMinimap => self.show_minimap = !self.show_minimap,
            Command::Timeline => self.toggle_timeline(cx),
            Command::Board => self.toggle_board(cx),
            Command::GroupCards(by) => self.group_cards(by, cx),
            Command::MoveLeft | Command::MoveRight => {
                self.show_message("Cards are on the task board", cx)
            }
            Command::Assistant => self.toggle_assistant(window, cx),
            Command::Zen => self.zen = !self.zen,
            Command::Present => self.present(false, window, cx),
            Command::PresentHere => self.present(true, window, cx),

            Command::AddSheet
            | Command::AddDiagram(_)
            | Command::DuplicateSheet
            | Command::DeleteSheet
            | Command::NextSheet
            | Command::PreviousSheet => self.run_sheet_command(command, cx),
        }
        cx.notify();
    }

    fn time_travel(
        &mut self,
        step: fn(&mut Book) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_edit.is_some() {
            self.finish_editing(window, cx);
        }
        let before = self.history.document().clone();
        if step(&mut self.history) {
            let after = self.history.document();
            // The map now belongs to another file, or to none.
            let crossed = self.replaced.as_ref().is_some_and(|(old, new)| {
                (&before, after) == (new, old) || (&before, after) == (old, new)
            });
            if crossed {
                self.path = None;
                self.file_name.clear();
                self.fit_pending = true;
            }
            self.document_changed(cx);
        } else {
            self.tell_refusal(cx);
        }
    }

    /// Escape backs out of the innermost thing that is open.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.close_dialog(window, cx);
        } else if self.renaming_sheet.take().is_some() {
            window.focus(&self.focus_handle, cx);
        } else if self.connecting.is_some() || self.drag.is_active() {
            self.connecting = None;
            self.drag = Drag::None;
            self.relayout(true);
        } else if self.zen {
            self.zen = false;
        } else if self.focus.is_some() {
            self.focus_on(None, cx);
        } else if self.focus_handle.is_focused(window) {
            self.select(Selection::None, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
    }

    fn add_topic(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = self.current();
        let id = self.primary().unwrap_or(sheet.root);
        let is_root = id == sheet.root || Some(id) == self.focus;
        let index = sheet.index_in_parent(id);
        let parent = sheet.topic(id).parent;
        let selected = self.topics().to_vec();
        let below = self.shown.get(&id).copied().unwrap_or_default();
        let blank = || TopicTree::new("");
        match (command, parent, index) {
            (Command::AddFloating, ..) => {
                let at = (below.center().x, below.bottom() + 70.);
                self.add_and_edit(|s| Some(s.insert_floating(at, blank())), window, cx);
            }
            (Command::Summary, ..) => {
                if sheet.sibling_range(&selected).is_none() {
                    return self.show_message("Select neighbouring topics to summarise", cx);
                }
                self.add_and_edit(|s| s.add_summary(&selected, ""), window, cx);
            }
            (Command::AddParent, Some(_), Some(_)) if !is_root => {
                self.add_and_edit(|s| s.insert_parent(id, Content::default()), window, cx);
            }
            (Command::AddSibling, Some(parent), Some(index)) if !is_root => {
                let insert = |s: &mut Sheet| Some(s.insert(parent, index + 1, blank()));
                self.add_and_edit(insert, window, cx);
            }
            (Command::AddSiblingBefore, Some(parent), Some(index)) if !is_root => {
                let insert = |s: &mut Sheet| Some(s.insert(parent, index, blank()));
                self.add_and_edit(insert, window, cx);
            }
            // Roots, floating and summary topics have no siblings.
            _ => self.add_and_edit(|s| Some(s.append(id, blank())), window, cx),
        }
    }

    fn delete_selection(&mut self, cx: &mut Context<Self>) {
        match self.selection.clone() {
            Selection::None => {}
            Selection::Relationship(index) => {
                self.edit(cx, |sheet| {
                    sheet.relationships.remove(index);
                });
                self.select(Selection::None, cx);
            }
            Selection::Boundary(id, index) => {
                self.edit(cx, |sheet| {
                    if let Some(topic) = sheet.topic_mut(id) {
                        topic.boundaries.remove(index);
                    }
                });
                self.select(Selection::None, cx);
            }
            Selection::Callout(id, index) => {
                self.edit(cx, |sheet| {
                    sheet.edit(id, |content| drop(content.callouts.remove(index)));
                });
                self.select(Selection::Topics(vec![id]), cx);
            }
            Selection::Row(id, index) => self.delete_row(id, index, cx),
            Selection::Topics(ids) => {
                let ids = self.current().topmost(&ids);
                let next = ids.first().and_then(|id| self.neighbour_after_delete(*id));
                self.edit(cx, |sheet| sheet.remove_all(&ids));
                if let Some(next) = next.filter(|id| self.current().get(*id).is_some()) {
                    self.select_topic(next, cx);
                }
            }
        }
    }

    /// The topic to select once `id` is gone.
    fn neighbour_after_delete(&self, id: TopicId) -> Option<TopicId> {
        let sheet = self.current();
        if sheet.is_sequence() {
            return sheet.slot_after(id).before.or(self.previous_shape(id));
        }
        let parent = sheet.topic(id).parent?;
        let siblings = &sheet.topic(parent).children;
        let neighbour = sheet.index_in_parent(id).and_then(|index| {
            let previous = index.checked_sub(1).and_then(|i| siblings.get(i));
            siblings.get(index + 1).or(previous).copied()
        });
        let parent = (!sheet.is_diagram()).then_some(parent);
        neighbour.or(parent)
    }

    fn delete_single(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.primary() else { return };
        let parent = self.current().topic(id).parent;
        self.edit(cx, |sheet| sheet.remove_single(id));
        if let Some(parent) = parent {
            self.select_topic(parent, cx);
        }
    }

    fn move_among_siblings(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(id) = self.primary() else { return };
        let sheet = self.current();
        let (Some(parent), Some(index)) = (sheet.topic(id).parent, sheet.index_in_parent(id))
        else {
            return;
        };
        // `move_to` counts positions before the topic is taken out.
        let target = if by < 0 {
            index.checked_sub(1)
        } else {
            Some(index + 2)
        };
        let last = sheet.topic(parent).children.len();
        if let Some(target) = target.filter(|target| *target <= last) {
            self.edit(cx, |sheet| sheet.move_to(id, parent, target));
        }
    }

    /// Sets the selected topics free where they are.
    fn detach_selected(&mut self, cx: &mut Context<Self>) {
        let sheet = self.current();
        let mut ids = sheet.topmost(self.topics());
        ids.retain(|id| sheet.topic(*id).parent.is_some());
        if ids.is_empty() {
            return self.show_message("Select a topic that has a parent", cx);
        }
        let layout = self.layout.clone();
        self.edit(cx, |sheet| {
            for id in &ids {
                if let Some(node) = layout.nodes.get(id) {
                    let center = node.rect.center();
                    sheet.move_floating(*id, (center.x, center.y));
                }
            }
        });
    }

    /// Whether the selection has something that was moved or bent by hand.
    fn is_placed_by_hand(&self) -> bool {
        let sheet = self.current();
        match &self.selection {
            Selection::Relationship(index) => sheet.relationships[*index].bend.is_some(),
            Selection::Topics(ids) => ids.iter().any(|id| sheet.topic(*id).offset.is_some()),
            _ => false,
        }
    }

    /// Whether a command of the context menu can do something with the selection.
    fn applies(&self, command: Command) -> bool {
        match command {
            Command::ArrangeAutomatically => self.is_placed_by_hand(),
            Command::Detach => {
                let id = self.primary();
                id.is_some_and(|id| self.current().topic(id).parent.is_some())
            }
            _ => true,
        }
    }

    fn arrange_automatically(&mut self, cx: &mut Context<Self>) {
        if !self.is_placed_by_hand() {
            return self.show_message("Select a topic or line that was moved by hand", cx);
        }
        let selection = self.selection.clone();
        self.edit(cx, |sheet| match selection {
            Selection::Relationship(index) => sheet.relationships[index].bend = None,
            Selection::Topics(ids) => {
                for id in ids {
                    sheet.move_beside_parent(id, None);
                }
            }
            _ => {}
        });
    }

    fn toggle_collapse(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.primary() {
            self.toggle_collapsed(id, cx);
        }
    }

    fn toggle_collapsed(&mut self, id: TopicId, cx: &mut Context<Self>) {
        self.edit(cx, |sheet| {
            if !sheet.topic(id).children.is_empty() {
                sheet.edit(id, |content| content.collapsed = !content.collapsed);
            }
        });
    }

    /// Cycles through no to-do, open and done.
    fn toggle_task(&mut self, cx: &mut Context<Self>) {
        let state = self
            .primary()
            .map(|id| self.current().content(id).markers.task);
        let next = match state.flatten() {
            None => Some(false),
            Some(false) => Some(true),
            Some(true) => None,
        };
        self.edit_selected(cx, |content| content.markers.task = next);
    }

    fn add_boundary(&mut self, cx: &mut Context<Self>) {
        let ids = self.topics().to_vec();
        let Some((parent, ..)) = self.current().sibling_range(&ids) else {
            return self.show_message("Select neighbouring topics to frame", cx);
        };
        self.edit(cx, |sheet| sheet.add_boundary(&ids));
        let count = self.current().topic(parent).boundaries.len();
        self.select(Selection::Boundary(parent, count.saturating_sub(1)), cx);
    }

    /// Leaves the timeline or the board. Returns whether one was open.
    fn show_map(&mut self) -> bool {
        self.timeline.take().is_some() | self.board.take().is_some()
    }

    fn focus_on(&mut self, target: Option<TopicId>, cx: &mut Context<Self>) {
        self.focus = target;
        self.relayout(true);
        self.fit(cx);
    }

    // ---- sheets --------------------------------------------------------

    fn run_sheet_command(&mut self, command: Command, cx: &mut Context<Self>) {
        let count = self.history.document().sheets.len();
        let index = self.sheet;
        match command {
            Command::NextSheet => self.show_sheet((index + 1) % count, cx),
            Command::PreviousSheet => self.show_sheet((index + count - 1) % count, cx),
            Command::DeleteSheet if count == 1 => {
                self.show_message("A map needs at least one sheet", cx)
            }
            Command::DeleteSheet => {
                // Sheets it knows by number would shift.
                self.stop_answer(cx);
                if self.edit_document(cx, |d| d.sheets.remove(index)).1 {
                    self.show_sheet(index.min(count - 2), cx);
                }
            }
            Command::DuplicateSheet => {
                let mut sheet = self.current().clone();
                sheet.title.push_str(" copy");
                // Links lead to the original.
                sheet.id = 0;
                self.add_sheet(sheet, cx);
            }
            Command::AddSheet | Command::AddDiagram(_) => {
                let number = count + 1;
                let mut sheet = match command {
                    Command::AddDiagram(kind) => new_diagram(kind, number),
                    _ => Sheet::from_tree(format!("Map {number}"), TopicTree::new("Central Topic")),
                };
                let old = self.current();
                sheet.theme.clone_from(&old.theme);
                sheet.own_theme.clone_from(&old.own_theme);
                self.add_sheet(sheet, cx);
                // The last is the one to go on from.
                let last = self.current().shapes().pop();
                if let Some(id) = last.filter(|_| self.in_diagram()) {
                    self.select(Selection::Topics(vec![id]), cx);
                }
            }
            _ => {}
        }
    }

    /// Adds a sheet after the open one and shows it.
    fn add_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        // Sheets the assistant knows by number shift.
        self.stop_answer(cx);
        let index = self.sheet + 1;
        if self.edit_document(cx, |d| d.sheets.insert(index, sheet)).1 {
            self.show_sheet(index, cx);
        }
    }

    /// Picks a sheet that the selected topics lead to.
    fn link_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.topics().is_empty() {
            self.show_message("Select what should lead to a sheet", cx);
        } else if self.history.document().sheets.len() == 1 {
            self.show_message("There is no other sheet yet", cx);
        } else {
            self.open_dialog(Dialog::sheets(), window, cx);
        }
    }

    fn show_sheet(&mut self, index: usize, cx: &mut Context<Self>) {
        self.sheet = index.min(self.history.document().sheets.len() - 1);
        self.focus = None;
        self.title_edit = None;
        self.renaming_sheet = None;
        self.connecting = None;
        self.show_map();
        self.shown.clear();
        self.relayout(false);
        let sheet = self.current();
        let selection = if sheet.is_diagram() {
            Selection::None
        } else {
            Selection::Topics(vec![sheet.root])
        };
        self.select(selection, cx);
        self.camera_goal = None;
        self.fit_pending = true;
        self.fitted = true;
    }

    // ---- messages ------------------------------------------------------

    /// Shows a short notice at the bottom of the map.
    fn show_message(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.message = Some(message.into());
        let timer = cx.background_executor().timer(Duration::from_secs(4));
        self.message_timer = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| {
                this.message = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

fn begun_sequence(mut sheet: Sheet) -> Sheet {
    let [from, to] = ["Client", "Server"].map(|title| {
        let root = sheet.root;
        sheet.append(root, TopicTree::new(title))
    });
    let kind = Message::Call;
    let call = Part::Message { kind, from, to };
    sheet.append(sheet.root, step("Request", call));
    sheet
}

/// A diagram with something to go on from.
fn new_diagram(kind: Kind, number: usize) -> Sheet {
    let mut sheet = Sheet::new_diagram(format!("{} {number}", kind.name()), kind);
    let title = match kind {
        Kind::Flowchart => "Start",
        Kind::ConceptMap => "Idea",
        Kind::State => "First State",
        Kind::Entity => "Entity",
        Kind::Class => "Class",
        Kind::Sequence => return begun_sequence(sheet),
    };
    let mut tree = TopicTree::new(title);
    match kind {
        Kind::Flowchart => tree.content.style.shape = Some(Shape::Pill),
        Kind::Entity => tree.content.rows = vec![Row::parse(kind, "int id PK")],
        Kind::Class => tree.content.rows = vec![Row::parse(kind, "+int id")],
        Kind::ConceptMap | Kind::State | Kind::Sequence => {}
    }
    if kind == Kind::State {
        let mut start = TopicTree::new("");
        start.content.style.shape = Some(Shape::Start);
        let start = sheet.append(sheet.root, start);
        let first = sheet.append(sheet.root, tree);
        sheet.connect(start, first);
    } else {
        sheet.append(sheet.root, tree);
    }
    sheet
}
