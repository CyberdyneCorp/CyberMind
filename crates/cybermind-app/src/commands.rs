//! Every user command in one table. Key bindings, the native menu bar, the
//! command palette and the shortcut list are all generated from it.

use cybermind_core::Shape;
use cybermind_core::diagram::{Align, Kind};
use cybermind_core::kanban::Grouping;
use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem, PlatformTarget};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Export,
    Share,
    OpenShared,
    CloseShared,
    CheckForUpdates,
    Licences,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    DeleteSingle,
    SelectAll,
    CopyStyle,
    PasteStyle,
    ResetStyle,
    Find,
    AddChild,
    AddSibling,
    AddSiblingBefore,
    AddParent,
    AddFloating,
    EditTitle,
    EditNote,
    AddImage,
    AddEquation,
    AddCallout,
    LinkTopic,
    AttachFile,
    OpenLink,
    ToggleTask,
    Relationship,
    Boundary,
    Summary,
    MoveUp,
    MoveDown,
    SortChildren,
    ToggleCollapse,
    CollapseAll,
    ExpandAll,
    Up,
    Down,
    Left,
    Right,
    ExtendUp,
    ExtendDown,
    GoToRoot,
    Cancel,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Fit,
    FocusBranch,
    ToggleOutline,
    ToggleInspector,
    ToggleMinimap,
    Timeline,
    Board,
    GroupCards(Grouping),
    Assistant,
    Zen,
    Present,
    PresentHere,
    Palette,
    Shortcuts,
    LinkSheet,
    AddLane,
    AddRow,
    AddRemark,
    AddActivation,
    AddBranch,
    Detach,
    ArrangeAutomatically,
    MoveLeft,
    MoveRight,
    TidyUp,
    Align(Align),
    CopyMermaid,
    TurnIntoFlowchart,
    TurnIntoConceptMap,
    AddSheet,
    AddDiagram(Kind),
    DuplicateSheet,
    DeleteSheet,
    NextSheet,
    PreviousSheet,
}

/// Runs a [`Command`] through GPUI's action dispatch.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = cybermind, no_json)]
pub struct Run(pub Command);

#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = cybermind, no_json)]
pub struct Quit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    File,
    Edit,
    Topic,
    Diagram,
    View,
    Sheet,
    /// Works from the keyboard but would only be noise in menus.
    Navigate,
}

pub struct Entry {
    pub command: Command,
    pub name: &'static str,
    pub group: Group,
    /// `secondary` is Cmd on a Mac and Ctrl elsewhere, also in the browser.
    pub keys: &'static [&'static str],
    /// Active everywhere, not only while the map has the focus.
    pub global: bool,
}

const fn on_map(
    command: Command,
    name: &'static str,
    group: Group,
    keys: &'static [&'static str],
) -> Entry {
    Entry {
        command,
        name,
        group,
        keys,
        global: false,
    }
}

const fn global(
    command: Command,
    name: &'static str,
    group: Group,
    keys: &'static [&'static str],
) -> Entry {
    Entry {
        command,
        name,
        group,
        keys,
        global: true,
    }
}

use Command as C;
use Group as G;

pub static COMMANDS: &[Entry] = &[
    // Browsers reserve secondary-n, so there is a second binding.
    global(
        C::New,
        "New Map…",
        G::File,
        &["secondary-n", "secondary-alt-n"],
    ),
    global(C::Open, "Open or Import…", G::File, &["secondary-o"]),
    global(C::Save, "Save", G::File, &["secondary-s"]),
    global(C::SaveAs, "Save As…", G::File, &["secondary-shift-s"]),
    global(C::Export, "Export…", G::File, &["secondary-e"]),
    global(C::Share, "Share…", G::File, &[]),
    global(C::OpenShared, "Open Shared Map…", G::File, &[]),
    global(C::CloseShared, "Close Shared Map", G::File, &[]),
    global(C::CheckForUpdates, "Check for Updates…", G::File, &[]),
    global(C::Licences, "Licences…", G::File, &[]),
    global(C::Undo, "Undo", G::Edit, &["secondary-z"]),
    global(
        C::Redo,
        "Redo",
        G::Edit,
        &["secondary-shift-z", "secondary-y"],
    ),
    on_map(C::Cut, "Cut", G::Edit, &["secondary-x"]),
    on_map(C::Copy, "Copy", G::Edit, &["secondary-c"]),
    on_map(C::Paste, "Paste", G::Edit, &["secondary-v"]),
    on_map(C::Duplicate, "Duplicate", G::Edit, &["secondary-d"]),
    on_map(C::Delete, "Delete", G::Edit, &["delete", "backspace"]),
    on_map(
        C::DeleteSingle,
        "Delete, Keep Subtopics",
        G::Edit,
        &["secondary-backspace", "secondary-delete"],
    ),
    on_map(C::SelectAll, "Select All", G::Edit, &["secondary-a"]),
    on_map(C::CopyStyle, "Copy Style", G::Edit, &["secondary-alt-c"]),
    on_map(C::PasteStyle, "Paste Style", G::Edit, &["secondary-alt-v"]),
    on_map(C::ResetStyle, "Reset Style", G::Edit, &["secondary-alt-0"]),
    global(C::Find, "Find Topic…", G::Edit, &["secondary-f"]),
    on_map(C::AddChild, "Add Subtopic", G::Topic, &["tab", "insert"]),
    on_map(C::AddSibling, "Add Topic After", G::Topic, &["enter"]),
    on_map(
        C::AddSiblingBefore,
        "Add Topic Before",
        G::Topic,
        &["shift-enter"],
    ),
    on_map(
        C::AddParent,
        "Add Parent Topic",
        G::Topic,
        &["secondary-enter"],
    ),
    on_map(
        C::AddFloating,
        "Add Floating Topic",
        G::Topic,
        &["secondary-shift-enter"],
    ),
    on_map(C::EditTitle, "Edit Title", G::Topic, &["f2", "space"]),
    on_map(
        C::EditNote,
        "Edit Note",
        G::Topic,
        &["secondary-shift-n", "f4"],
    ),
    on_map(C::AddImage, "Add Image…", G::Topic, &["secondary-shift-i"]),
    on_map(
        C::AddEquation,
        "Add Equation",
        G::Topic,
        &["secondary-shift-e"],
    ),
    on_map(C::AddCallout, "Add Callout", G::Topic, &["alt-c"]),
    on_map(C::LinkTopic, "Link to Topic", G::Topic, &["alt-l"]),
    on_map(C::LinkSheet, "Link to Sheet…", G::Topic, &[]),
    on_map(C::AttachFile, "Attach File…", G::Topic, &[]),
    on_map(C::OpenLink, "Open Link", G::Topic, &["secondary-shift-o"]),
    on_map(
        C::ToggleTask,
        "Toggle To-do",
        G::Topic,
        &["secondary-t", "alt-t"],
    ),
    on_map(
        C::Relationship,
        "Add Relationship",
        G::Topic,
        &["secondary-shift-r", "alt-j"],
    ),
    on_map(
        C::Boundary,
        "Add Boundary",
        G::Topic,
        &["secondary-shift-b", "alt-b"],
    ),
    on_map(
        C::Summary,
        "Add Summary",
        G::Topic,
        &["secondary-]", "alt-s"],
    ),
    on_map(C::MoveUp, "Move Up", G::Topic, &["alt-up"]),
    on_map(C::MoveDown, "Move Down", G::Topic, &["alt-down"]),
    on_map(C::Detach, "Detach from Parent", G::Topic, &[]),
    on_map(
        C::ArrangeAutomatically,
        "Back to Automatic Place",
        G::Topic,
        &[],
    ),
    on_map(C::SortChildren, "Sort Subtopics A–Z", G::Topic, &[]),
    on_map(C::TurnIntoFlowchart, "Turn Into Flowchart", G::Topic, &[]),
    on_map(C::AddLane, "Add Lane", G::Diagram, &["alt-n"]),
    on_map(C::AddRow, "Add Attribute or Member", G::Diagram, &["alt-r"]),
    on_map(C::AddRemark, "Add Note to Sequence", G::Diagram, &["alt-o"]),
    on_map(C::AddActivation, "Add Activation", G::Diagram, &["alt-a"]),
    on_map(C::AddBranch, "Add Branch", G::Diagram, &["alt-e"]),
    on_map(C::TidyUp, "Tidy Up", G::Diagram, &["alt-u"]),
    on_map(
        C::Align(Align::Left),
        "Align Left Edges",
        G::Diagram,
        &["alt-shift-left"],
    ),
    on_map(
        C::Align(Align::Center),
        "Align Centres in a Column",
        G::Diagram,
        &[],
    ),
    on_map(
        C::Align(Align::Right),
        "Align Right Edges",
        G::Diagram,
        &["alt-shift-right"],
    ),
    on_map(
        C::Align(Align::Top),
        "Align Top Edges",
        G::Diagram,
        &["alt-shift-up"],
    ),
    on_map(
        C::Align(Align::Middle),
        "Align Centres in a Row",
        G::Diagram,
        &[],
    ),
    on_map(
        C::Align(Align::Bottom),
        "Align Bottom Edges",
        G::Diagram,
        &["alt-shift-down"],
    ),
    on_map(
        C::Align(Align::Across),
        "Distribute Across",
        G::Diagram,
        &[],
    ),
    on_map(C::Align(Align::Down), "Distribute Down", G::Diagram, &[]),
    on_map(C::CopyMermaid, "Copy as Mermaid", G::Diagram, &[]),
    on_map(
        C::ToggleCollapse,
        "Collapse or Expand",
        G::View,
        &["secondary-/", "/"],
    ),
    on_map(
        C::CollapseAll,
        "Collapse All",
        G::View,
        &["secondary-alt-/"],
    ),
    on_map(C::ExpandAll, "Expand All", G::View, &["secondary-shift-/"]),
    global(
        C::ZoomIn,
        "Zoom In",
        G::View,
        &["secondary-=", "secondary-+"],
    ),
    global(C::ZoomOut, "Zoom Out", G::View, &["secondary--"]),
    global(C::ZoomReset, "Actual Size", G::View, &["secondary-0"]),
    global(
        C::Fit,
        "Fit Map",
        G::View,
        &["secondary-9", "secondary-shift-0"],
    ),
    on_map(C::FocusBranch, "Focus on Branch", G::View, &["f6"]),
    global(
        C::ToggleOutline,
        "Outline",
        G::View,
        &["secondary-shift-l", "f7"],
    ),
    global(
        C::ToggleInspector,
        "Format Panel",
        G::View,
        &["secondary-alt-i", "f8"],
    ),
    global(C::ToggleMinimap, "Overview Map", G::View, &["f9"]),
    global(
        C::Timeline,
        "Task Timeline",
        G::View,
        &["secondary-shift-g", "f10"],
    ),
    global(
        C::Board,
        "Task Board",
        G::View,
        &["secondary-shift-k", "f3"],
    ),
    global(
        C::GroupCards(Grouping::Progress),
        "Task Board by Progress",
        G::View,
        &[],
    ),
    global(
        C::GroupCards(Grouping::Person),
        "Task Board by Person",
        G::View,
        &[],
    ),
    global(
        C::GroupCards(Grouping::Priority),
        "Task Board by Priority",
        G::View,
        &[],
    ),
    global(
        C::GroupCards(Grouping::Label),
        "Task Board by Label",
        G::View,
        &[],
    ),
    global(C::Assistant, "Assistant", G::View, &["secondary-j"]),
    global(C::Zen, "Zen Mode", G::View, &["secondary-shift-f"]),
    global(C::Present, "Present", G::View, &["secondary-alt-p", "f5"]),
    global(
        C::PresentHere,
        "Present from Selection",
        G::View,
        &["shift-f5"],
    ),
    global(
        C::Palette,
        "Command Palette…",
        G::View,
        &["secondary-k", "secondary-shift-p"],
    ),
    global(C::Shortcuts, "Keyboard Shortcuts", G::View, &["f1"]),
    global(
        C::AddSheet,
        "New Mind Map Sheet",
        G::Sheet,
        &["secondary-alt-t"],
    ),
    global(
        C::AddDiagram(Kind::Flowchart),
        "New Flowchart Sheet",
        G::Sheet,
        &["secondary-alt-f"],
    ),
    global(
        C::AddDiagram(Kind::ConceptMap),
        "New Concept Map Sheet",
        G::Sheet,
        &[],
    ),
    global(
        C::AddDiagram(Kind::State),
        "New State Diagram Sheet",
        G::Sheet,
        &[],
    ),
    global(
        C::AddDiagram(Kind::Entity),
        "New Database Diagram Sheet",
        G::Sheet,
        &[],
    ),
    global(
        C::AddDiagram(Kind::Class),
        "New Class Diagram Sheet",
        G::Sheet,
        &[],
    ),
    global(
        C::AddDiagram(Kind::Sequence),
        "New Sequence Diagram Sheet",
        G::Sheet,
        &[],
    ),
    global(
        C::TurnIntoConceptMap,
        "Turn Map Into Concept Map",
        G::Sheet,
        &[],
    ),
    global(C::DuplicateSheet, "Duplicate Sheet", G::Sheet, &[]),
    global(C::DeleteSheet, "Delete Sheet", G::Sheet, &[]),
    global(
        C::NextSheet,
        "Next Sheet",
        G::Sheet,
        &["secondary-alt-right"],
    ),
    global(
        C::PreviousSheet,
        "Previous Sheet",
        G::Sheet,
        &["secondary-alt-left"],
    ),
    on_map(C::Up, "Select Above", G::Navigate, &["up"]),
    on_map(C::Down, "Select Below", G::Navigate, &["down"]),
    on_map(C::Left, "Select Left", G::Navigate, &["left"]),
    on_map(C::Right, "Select Right", G::Navigate, &["right"]),
    on_map(
        C::ExtendUp,
        "Extend Selection Up",
        G::Navigate,
        &["shift-up"],
    ),
    on_map(
        C::ExtendDown,
        "Extend Selection Down",
        G::Navigate,
        &["shift-down"],
    ),
    // Cards of the task board, and what is in a sequence.
    on_map(C::MoveLeft, "Move Left", G::Navigate, &["alt-left"]),
    on_map(C::MoveRight, "Move Right", G::Navigate, &["alt-right"]),
    on_map(C::GoToRoot, "Go to Central Topic", G::Navigate, &["home"]),
    global(C::Cancel, "Cancel", G::Navigate, &["escape"]),
];

impl Command {
    pub fn entry(self) -> &'static Entry {
        COMMANDS
            .iter()
            .find(|entry| entry.command == self)
            .expect("every command is in the table")
    }

    /// Whether it does something in a diagram of this kind, or in a mind map.
    pub fn fits(self, kind: Option<Kind>) -> bool {
        let only_map = matches!(
            self,
            C::AddSiblingBefore
                | C::AddParent
                | C::Summary
                | C::SortChildren
                | C::Detach
                | C::ArrangeAutomatically
                | C::ToggleCollapse
                | C::CollapseAll
                | C::ExpandAll
                | C::FocusBranch
                | C::TurnIntoFlowchart
                | C::TurnIntoConceptMap
        );
        let only_diagram = self.entry().group == G::Diagram;
        let Some(kind) = kind else {
            return !only_diagram;
        };
        let is_sequence = kind == Kind::Sequence;
        match self {
            C::AddLane => kind.groups().contains(&Shape::Lane),
            C::Boundary | C::DeleteSingle => !kind.groups().is_empty(),
            C::AddRow => kind.has_rows(),
            C::MoveUp | C::MoveDown => kind.has_rows() || is_sequence,
            C::AddRemark | C::AddActivation => is_sequence,
            C::AddBranch => is_sequence || kind == Kind::Flowchart,
            // The order says where everything is.
            C::TidyUp | C::Align(_) => !is_sequence,
            _ => !only_map,
        }
    }

    /// Whether it needs the server for shared maps.
    pub fn is_for_sharing(self) -> bool {
        matches!(self, C::Share | C::OpenShared | C::CloseShared)
    }

    /// Whether someone who may only view a map cannot use it.
    pub fn changes_map(self) -> bool {
        let group = self.entry().group;
        let only_looks = match self {
            C::Undo | C::Redo | C::MoveLeft | C::MoveRight => false,
            C::ToggleCollapse | C::CollapseAll | C::ExpandAll => false,
            C::Copy | C::SelectAll | C::CopyStyle | C::Find | C::EditNote | C::OpenLink => true,
            C::CopyMermaid | C::NextSheet | C::PreviousSheet => true,
            _ => matches!(group, G::File | G::View | G::Navigate),
        };
        !only_looks
    }

    /// Some commands do the same with shapes as with topics.
    pub fn name(self, kind: Option<Kind>) -> &'static str {
        match (self, kind) {
            (_, None) => self.entry().name,
            (_, Some(Kind::Sequence)) => self.name_in_sequence(),
            (C::AddChild, _) => "Add Next Shape",
            (C::AddSibling, _) => "Add Shape Beside",
            (C::AddFloating, _) => "Add Separate Shape",
            (C::Relationship, _) => "Connect Shapes",
            (C::Boundary, _) => "Group Shapes",
            (C::DeleteSingle, _) => "Ungroup",
            (C::LinkTopic, _) => "Link to Shape",
            (C::Find, _) => "Find Shape…",
            (C::Fit, _) => "Fit Diagram",
            _ => self.entry().name,
        }
    }

    fn name_in_sequence(self) -> &'static str {
        match self {
            C::AddChild => "Add Message or Answer",
            C::AddSibling => "Add Next",
            C::AddFloating => "Add Participant",
            C::Relationship => "Send Message To…",
            C::Boundary => "Put Into Fragment",
            C::DeleteSingle => "Take Fragment Apart",
            C::LinkTopic => "Link to Step",
            C::Find => "Find Step…",
            C::Fit => "Fit Diagram",
            C::AddRemark => "Add Note",
            _ => self.entry().name,
        }
    }
}

/// Key context of the map itself, and of the whole editor.
pub const MAP_CONTEXT: &str = "Map";
pub const EDITOR_CONTEXT: &str = "Editor";

/// A key binding in which `secondary-` means Cmd on a Mac and Ctrl elsewhere,
/// also when a browser on that system shows the app.
pub fn binding(keys: &str, action: impl Action, context: Option<&str>, cx: &App) -> KeyBinding {
    let context = context.map(|name| {
        let predicate = KeyBindingContextPredicate::parse(name);
        predicate.expect("context names are valid").into()
    });
    KeyBinding::load(keys, Box::new(action), context, false, None, cx)
        .expect("built-in shortcuts are valid")
}

/// Browsers keep these for new windows and tabs, so pages never see them.
const TAKEN_BY_BROWSERS: [&str; 3] = ["secondary-n", "secondary-t", "secondary-shift-n"];

pub fn bind_keys(cx: &mut App) {
    let on_web = cx.platform_info().target == PlatformTarget::Web;
    let usable = |keys: &&&str| !(on_web && TAKEN_BY_BROWSERS.contains(*keys));
    let mut bindings = Vec::new();
    for entry in COMMANDS {
        let context = if entry.global {
            EDITOR_CONTEXT
        } else {
            MAP_CONTEXT
        };
        for keys in entry.keys.iter().filter(usable) {
            bindings.push(binding(keys, Run(entry.command), Some(context), cx));
        }
    }
    bindings.push(binding("secondary-q", Quit, None, cx));
    cx.bind_keys(bindings);
}

/// The macOS menu bar, with the commands that do something in this kind of sheet.
pub fn menus(can_share: bool, kind: Option<Kind>) -> Vec<Menu> {
    let groups = [
        ("File", G::File),
        ("Edit", G::Edit),
        ("Topic", G::Topic),
        ("Diagram", G::Diagram),
        ("View", G::View),
        ("Sheet", G::Sheet),
    ];
    let app = Menu::new("CyberMind").items([MenuItem::action("Quit CyberMind", Quit)]);
    std::iter::once(app)
        .chain(groups.map(|(name, group)| {
            let entries = COMMANDS.iter().filter(move |entry| {
                let is_offered = can_share || !entry.command.is_for_sharing();
                entry.group == group && is_offered && entry.command.fits(kind)
            });
            let items = entries.map(|e| MenuItem::action(e.command.name(kind), Run(e.command)));
            Menu::new(name).items(items)
        }))
        .filter(|menu| !menu.items.is_empty())
        .collect()
}
