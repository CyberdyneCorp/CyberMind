//! Reading and changing maps through named tools with JSON arguments. This is
//! what AI assistants use, through MCP as well as inside the app.

use std::fmt::Write;

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::date::Date;
use crate::import;
use crate::math;
use crate::mermaid::{self, Chart, is_diagram_text};
use crate::model::{Callout, Content, Document, Sheet, Structure, TopicId, TopicTree};
use crate::note;
use crate::target::Target;
use crate::theme::THEMES;

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema of the arguments.
    pub schema: Value,
    pub changes: bool,
}

/// How to use the tools, for the assistant.
pub const GUIDE: &str = "Mind maps are trees of topics. Every topic has a number, shown as [7] by read_map; \
use these numbers to refer to topics. Read a map before you change it. Keep titles short, a few words, and put \
longer text into notes. Titles may contain LaTeX between dollar signs, such as $E=mc^2$. New topics are \
written as an indented Markdown list: `- [ ] ` starts a to-do, `(P1)` at the end sets the priority, \
`` `label` `` at the end adds a label, `[title](https://…)` adds a link, `(2026-01-05 to 2026-01-09)`, `(from 2026-01-05)` or `(due 2026-01-09)` at the end sets dates, `` `@Ana` `` assigns \
a person, and lines `> text` below a topic are its note. Notes are Markdown with LaTeX between dollar signs. \
In the structure `table`, every level is a column. In `matrix`, the subtopics of the central topic are the rows, \
and the label of each of their subtopics names its column. \
A sheet can also be a diagram, such as a flowchart. Diagrams are read with read_diagram and changed with write_diagram, \
both as Mermaid text: `flowchart` (also for concept maps), `stateDiagram-v2`, `erDiagram`, `classDiagram` or `sequenceDiagram`. The shape n7 is topic [7] for update_topics, delete_topics and search_topics. \
Messages, notes and fragments of a sequence diagram have no names there; search_topics tells their numbers. \
To make a new diagram, give add_sheet Mermaid text of one of these kinds instead of an outline.";

pub fn all() -> Vec<Tool> {
    let sheet = json!({ "type": "integer", "minimum": 1, "description": "Number of the sheet. Left out: the current one." });
    let topic = |text: &str| json!({ "type": "integer", "description": text });
    let topics = |text: &str| json!({ "type": "array", "items": { "type": "integer" }, "minItems": 1, "description": text });
    let structures: Vec<Value> = Structure::ALL.iter().map(|s| json!(s)).collect();
    let themes: Vec<&str> = THEMES.iter().map(|theme| &*theme.id).collect();
    let object = |properties: Value, required: &[&str]| {
        let mut schema = json!({
            "type": "object", "properties": properties, "required": required, "additionalProperties": false,
        });
        schema["properties"]["sheet"] = sheet.clone();
        schema
    };
    let tool = |name, changes, description, schema| Tool {
        name,
        description,
        schema,
        changes,
    };
    vec![
        tool(
            "read_map",
            false,
            "Shows the sheets of a map and the topics of one sheet as an indented outline with topic numbers, notes, markers and connections.",
            object(
                json!({
                    "topic": topic("Show only this topic and what is below it."),
                    "depth": { "type": "integer", "minimum": 0, "description": "How many levels to show. Left out: all." },
                }),
                &[],
            ),
        ),
        tool(
            "search_topics",
            false,
            "Finds topics whose title, note, labels or link contain a text, ignoring case.",
            object(json!({ "text": { "type": "string" } }), &["text"]),
        ),
        tool(
            "add_topics",
            true,
            "Adds one or more topics with their subtopics below a topic. Returns their numbers.",
            object(
                json!({
                    "parent": topic("Topic to add to."),
                    "outline": { "type": "string", "description": "New topics as an indented Markdown list." },
                    "position": { "type": "integer", "minimum": 0, "description": "How many of the parent's subtopics come first. Left out: added at the end." },
                }),
                &["parent", "outline"],
            ),
        ),
        tool(
            "update_topics",
            true,
            "Changes titles, notes, links, callouts, labels, people, dates, to-dos, priority or progress of topics. Only the given fields change; an empty text or list clears a field.",
            object(
                json!({ "updates": { "type": "array", "minItems": 1, "items": {
                    "type": "object", "required": ["topic"], "additionalProperties": false,
                    "properties": {
                        "topic": topic("Topic to change."),
                        "title": { "type": "string" },
                        "note": { "type": "string" },
                        "link": { "type": "string", "description": "Web address." },
                        "link_to": topic("Another topic this one leads to, instead of a web address."),
                        "callouts": { "type": "array", "items": { "type": "string" }, "description": "Short remarks in speech bubbles above the topic." },
                        "labels": { "type": "array", "items": { "type": "string" }, "description": "A label that begins with @ names a person the topic is assigned to." },
                        "start": { "type": "string", "description": "First day of the task, such as 2026-01-31." },
                        "due": { "type": "string", "description": "Last day of the task." },
                        "task": { "type": "string", "enum": ["none", "todo", "done"] },
                        "priority": { "type": "integer", "minimum": 0, "maximum": 7, "description": "1 is the highest, 0 removes it." },
                        "progress": { "type": "integer", "minimum": 0, "maximum": 100, "description": "Percent done." },
                    },
                } } }),
                &["updates"],
            ),
        ),
        tool(
            "move_topics",
            true,
            "Moves topics with everything below them to another parent or position.",
            object(
                json!({
                    "topics": topics("Topics to move, in their new order."),
                    "parent": topic("New parent."),
                    "position": { "type": "integer", "minimum": 0, "description": "How many of the parent's other subtopics come first. Left out: moved to the end." },
                }),
                &["topics", "parent"],
            ),
        ),
        tool(
            "delete_topics",
            true,
            "Deletes topics with everything below them.",
            object(
                json!({ "topics": topics("Topics to delete.") }),
                &["topics"],
            ),
        ),
        tool(
            "connect_topics",
            true,
            "Draws a relationship line from one topic to another, across branches.",
            object(
                json!({
                    "from": topic("Start of the line."), "to": topic("End of the line."),
                    "title": { "type": "string", "description": "Text on the line." },
                }),
                &["from", "to"],
            ),
        ),
        tool(
            "group_topics",
            true,
            "Puts a titled frame around neighbouring topics with the same parent, or a bracket that leads to a summary topic.",
            object(
                json!({
                    "topics": topics("The first and last topic, or all of them."),
                    "kind": { "type": "string", "enum": ["frame", "summary"] },
                    "title": { "type": "string" },
                }),
                &["topics", "kind", "title"],
            ),
        ),
        tool(
            "set_sheet",
            true,
            "Changes the title, structure or theme of a sheet.",
            object(
                json!({
                    "title": { "type": "string" },
                    "structure": { "type": "string", "enum": structures },
                    "theme": { "type": "string", "enum": themes },
                }),
                &[],
            ),
        ),
        tool(
            "add_sheet",
            true,
            "Adds a sheet with a new map or diagram to the document.",
            json!({
                "type": "object", "required": ["title", "outline"], "additionalProperties": false,
                "properties": {
                    "title": { "type": "string" },
                    "outline": { "type": "string", "description": "Indented Markdown list whose single top item is the central topic, or Mermaid text (flowchart, stateDiagram-v2, erDiagram, classDiagram or sequenceDiagram) for a diagram." },
                },
            }),
        ),
        tool(
            "read_diagram",
            false,
            "Shows a diagram sheet as Mermaid text. Every shape is called n and its number. Notes and other details follow after the diagram.",
            object(json!({}), &[]),
        ),
        tool(
            "write_diagram",
            true,
            "Replaces the contents of a diagram sheet with a whole Mermaid text. Shapes that keep their names from read_diagram, such as n7, keep their notes, pictures and positions; use new names for new shapes. Shapes that are left out are deleted. Subgraphs are groups, and subgraphs of the class `lane` are swimlanes. In state, ER and class diagrams, use names such as n7 with titles: `state \"Title\" as n7`, `n7[\"Title\"]`, `class n7[\"Title\"]`. In sequence diagrams, use `participant n7 as Title` or `actor n7 as Title` before the messages; steps that stay the same keep their notes.",
            object(
                json!({ "mermaid": { "type": "string", "description": "The whole diagram, beginning with the kind that read_diagram shows, such as `flowchart TD`." } }),
                &["mermaid"],
            ),
        ),
    ]
}

/// Runs a tool. `current` is the sheet used when the arguments name none. The
/// document stays as it was if there is an error.
pub fn call(document: &mut Document, current: usize, name: &str, args: Value) -> Result<String> {
    let mut args = args;
    let sheet = args.as_object_mut().and_then(|args| args.remove("sheet"));
    let index = match sheet {
        None | Some(Value::Null) => current,
        Some(number) => {
            let number = number.as_u64().context("`sheet` must be a number")?;
            (number as usize)
                .checked_sub(1)
                .context("sheets are numbered from 1")?
        }
    };
    let count = document.sheets.len();
    ensure!(index < count, "there are only {count} sheets");
    let sheet = &document.sheets[index];
    match name {
        "read_map" => return read_map(document, index, parse(args)?),
        "search_topics" => return search(sheet, parse(args)?),
        "add_sheet" => return add_sheet(document, parse(args)?),
        "read_diagram" => {
            let NoArguments {} = parse(args)?;
            return read_diagram(sheet, index);
        }
        _ => {}
    }
    let only_maps = [
        "add_topics",
        "move_topics",
        "connect_topics",
        "group_topics",
    ];
    ensure!(
        !(sheet.is_diagram() && only_maps.contains(&name)),
        "sheet {} is a diagram: use read_diagram and write_diagram",
        index + 1
    );
    let mut sheet = sheet.clone();
    let done = match name {
        "add_topics" => add_topics(&mut sheet, parse(args)?)?,
        "update_topics" => update_topics(&mut sheet, parse(args)?)?,
        "move_topics" => move_topics(&mut sheet, parse(args)?)?,
        "delete_topics" => delete_topics(&mut sheet, parse(args)?)?,
        "connect_topics" => connect_topics(&mut sheet, parse(args)?)?,
        "group_topics" => group_topics(&mut sheet, parse(args)?)?,
        "set_sheet" => set_sheet(&mut sheet, parse(args)?)?,
        "write_diagram" => write_diagram(&mut sheet, parse(args)?)?,
        _ => bail!("there is no tool called {name}"),
    };
    document.sheets[index] = sheet;
    Ok(done)
}

fn parse<T: DeserializeOwned>(args: Value) -> Result<T> {
    let args = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(args).context("the arguments do not fit")
}

fn known(sheet: &Sheet, number: u64) -> Result<TopicId> {
    let id = TopicId(number);
    let hidden = sheet.is_diagram() && id == sheet.root;
    ensure!(
        sheet.get(id).is_some() && !hidden,
        "there is no topic [{number}]"
    );
    Ok(id)
}

fn all_known(sheet: &Sheet, numbers: &[u64]) -> Result<Vec<TopicId>> {
    ensure!(!numbers.is_empty(), "no topics were given");
    numbers.iter().map(|n| known(sheet, *n)).collect()
}

fn one_line(text: &str) -> String {
    text.replace('\n', " / ")
}

// ---- reading -----------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadMap {
    topic: Option<u64>,
    depth: Option<usize>,
}

fn read_map(document: &Document, index: usize, args: ReadMap) -> Result<String> {
    let sheet = &document.sheets[index];
    let mut out = String::new();
    if document.sheets.len() > 1 {
        for (n, sheet) in document.sheets.iter().enumerate() {
            let kind = sheet.diagram.map(|d| format!(" ({})", d.kind.name()));
            let kind = kind.unwrap_or_default().to_lowercase();
            let _ = writeln!(out, "Sheet {}: {}{kind}", n + 1, sheet.title);
        }
    }
    if sheet.is_diagram() {
        return Ok(out + &read_diagram(sheet, index)?);
    }
    let structure = json!(sheet.structure);
    let _ = writeln!(
        out,
        "Topics of sheet {} \"{}\", structure {}, theme {}:",
        index + 1,
        sheet.title,
        structure.as_str().unwrap_or_default(),
        sheet.look().id
    );
    let depth = args.depth.unwrap_or(usize::MAX);
    match args.topic {
        Some(number) => outline(sheet, known(sheet, number)?, 0, depth, &mut out),
        None => {
            outline(sheet, sheet.root, 0, depth, &mut out);
            for id in &sheet.floating {
                out.push_str("Floating:\n");
                outline(sheet, *id, 0, depth, &mut out);
            }
        }
    }
    if args.topic.is_none() {
        for line in &sheet.relationships {
            let title = one_line(&line.title);
            let _ = writeln!(out, "Line [{}] -> [{}] {title}", line.from.0, line.to.0);
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

fn read_diagram(sheet: &Sheet, index: usize) -> Result<String> {
    let number = index + 1;
    let diagram = sheet.diagram;
    let diagram = diagram.with_context(|| format!("sheet {number} is a mind map: use read_map"))?;
    let mut out = format!(
        "Sheet {number} \"{}\", {}, theme {}:\n```mermaid\n{}```\n",
        sheet.title,
        diagram.kind.name().to_lowercase(),
        sheet.look().id,
        mermaid::text(sheet)
    );
    // Only what the diagram does not tell.
    for id in sheet.shapes() {
        let content = sheet.content(id);
        let mut plain = Content::default();
        plain.title.clone_from(&content.title);
        if describe(id, content) != describe(id, &plain)
            || !content.note.is_empty()
            || !content.callouts.is_empty()
        {
            outline(sheet, id, 0, 0, &mut out);
        }
    }
    Ok(out)
}

fn outline(sheet: &Sheet, id: TopicId, level: usize, depth: usize, out: &mut String) {
    let topic = sheet.topic(id);
    let indent = "  ".repeat(level);
    let content = &topic.content;
    let _ = writeln!(out, "{indent}{}", describe(id, content));
    for callout in &content.callouts {
        let _ = writeln!(out, "{indent}    Callout: {}", one_line(&callout.title));
    }
    for line in content.note.lines() {
        let _ = writeln!(out, "{indent}    > {line}");
    }
    if level >= depth {
        let below = sheet.subtree(id).len() - 1;
        if below > 0 {
            let _ = writeln!(out, "{indent}  … {below} more topics below");
        }
        return;
    }
    for child in &topic.children {
        outline(sheet, *child, level + 1, depth, out);
    }
    for frame in &topic.boundaries {
        let (first, last) = (frame.first.0, frame.last.0);
        let _ = writeln!(
            out,
            "{indent}  Frame around [{first}] to [{last}]: {}",
            one_line(&frame.title)
        );
    }
    for summary in &topic.summaries {
        let (first, last) = (summary.first.0, summary.last.0);
        let _ = writeln!(out, "{indent}  Summary of [{first}] to [{last}]:");
        outline(
            sheet,
            summary.topic,
            level + 2,
            depth.saturating_add(1),
            out,
        );
    }
}

/// One line with everything about a topic but its note.
fn describe(id: TopicId, content: &Content) -> String {
    let mut line = format!("[{}] {}", id.0, one_line(content.caption()));
    let markers = &content.markers;
    let mut facts: Vec<String> = Vec::new();
    facts.extend(
        markers
            .task
            .map(|done| if done { "done" } else { "todo" }.to_owned()),
    );
    facts.extend(markers.priority.map(|p| format!("priority {p}")));
    facts.extend(
        markers
            .progress
            .map(|p| format!("{}% done", u32::from(p) * 100 / 8)),
    );
    facts.extend(markers.flag.map(|f| format!("{} flag", f.name())));
    facts.extend(markers.star.then(|| "star".to_owned()));
    if !content.labels.is_empty() {
        facts.push(format!("labels: {}", content.labels.join(", ")));
    }
    facts.extend(content.link.as_ref().map(|link| match link {
        Target::Address(address) => format!("link: {address}"),
        Target::Topic { topic } => format!("link to [{}]", topic.0),
        Target::Sheet { .. } => "link to another sheet".to_owned(),
        Target::File(file) => format!("file: {} ({})", file.name, file.size()),
    }));
    facts.extend(content.start.map(|date| format!("starts {date}")));
    facts.extend(content.due.map(|date| format!("due {date}")));
    if content.image.is_some() && !content.title.is_empty() {
        facts.push("has an image".to_owned());
    }
    if !facts.is_empty() {
        let _ = write!(line, "  {{{}}}", facts.join("; "));
    }
    line
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    text: String,
}

fn search(sheet: &Sheet, args: Search) -> Result<String> {
    const MOST: usize = 100;
    let wanted = args.text.trim().to_lowercase();
    ensure!(!wanted.is_empty(), "the text to search for is empty");
    let matches = |content: &Content| {
        let labels = content.labels.join("\n");
        let callouts = content.callouts.iter().map(|c| c.title.as_str());
        [&content.title, &content.note, content.address(), &labels]
            .into_iter()
            .chain(callouts)
            .any(|text| text.to_lowercase().contains(&wanted))
    };
    let all = if sheet.is_diagram() {
        sheet.shapes()
    } else {
        sheet.all()
    };
    let all = all.into_iter();
    let found: Vec<TopicId> = all.filter(|id| matches(sheet.content(*id))).collect();
    if found.is_empty() {
        return Ok("No topic contains this text.".to_owned());
    }
    let mut out = String::new();
    for id in found.iter().take(MOST) {
        let mut path = sheet.ancestors(*id);
        path.reverse();
        path.retain(|id| !(sheet.is_diagram() && *id == sheet.root));
        let path = path.iter().map(|id| one_line(sheet.content(*id).caption()));
        let path: String = path.map(|title| title + " > ").collect();
        let _ = writeln!(out, "{path}{}", describe(*id, sheet.content(*id)));
    }
    if found.len() > MOST {
        let _ = writeln!(out, "… and {} more", found.len() - MOST);
    }
    Ok(out)
}

// ---- changing ----------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddTopics {
    parent: u64,
    outline: String,
    position: Option<usize>,
}

fn add_topics(sheet: &mut Sheet, args: AddTopics) -> Result<String> {
    let parent = known(sheet, args.parent)?;
    let trees = import::topics(&args.outline)?;
    let problems = problems(&trees);
    let start = args.position.unwrap_or(usize::MAX);
    let mut out = String::from("Added:\n");
    for (offset, tree) in trees.into_iter().enumerate() {
        let id = sheet.insert(parent, start.saturating_add(offset), tree);
        outline(sheet, id, 0, usize::MAX, &mut out);
    }
    Ok(out + &problems)
}

/// Formulas that will show as plain text, so that they can be corrected.
fn problems(trees: &[TopicTree]) -> String {
    let mut out = String::new();
    for tree in trees {
        out.push_str(&problem(&tree.content.title));
        out.push_str(&problems(&tree.children));
    }
    out
}

fn problem(title: &str) -> String {
    let problem = math::problem(title);
    problem.map_or(String::new(), |problem| {
        format!("The LaTeX in \"{title}\" cannot be shown: {problem}\n")
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateTopics {
    updates: Vec<Update>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    topic: u64,
    title: Option<String>,
    note: Option<String>,
    link: Option<String>,
    link_to: Option<u64>,
    callouts: Option<Vec<String>>,
    start: Option<Day>,
    due: Option<Day>,
    labels: Option<Vec<String>>,
    task: Option<Task>,
    priority: Option<u8>,
    progress: Option<u8>,
}

/// A date, or nothing for an empty text.
struct Day(Option<Date>);

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.is_empty() {
            return Ok(Day(None));
        }
        let date = text.parse().map_err(serde::de::Error::custom)?;
        Ok(Day(Some(date)))
    }
}

/// Callouts that stay the same keep what XMind said about them.
fn set_callouts(content: &mut Content, titles: Vec<String>) {
    let mut old = std::mem::take(&mut content.callouts);
    let titles = titles.into_iter().filter(|title| !title.is_empty());
    let callout = |title: String| match old.iter().position(|c| c.title == title) {
        Some(index) => old.remove(index),
        None => Callout {
            title,
            original: None,
        },
    };
    content.callouts = titles.map(callout).collect();
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Task {
    None,
    Todo,
    Done,
}

fn update_topics(sheet: &mut Sheet, args: UpdateTopics) -> Result<String> {
    ensure!(!args.updates.is_empty(), "no updates were given");
    let mut out = String::from("Now:\n");
    for update in args.updates {
        let id = known(sheet, update.topic)?;
        ensure!(
            update.priority.is_none_or(|p| p <= 7),
            "priorities go from 1 to 7"
        );
        ensure!(
            update.progress.is_none_or(|p| p <= 100),
            "progress is a percentage"
        );
        if let Some(target) = update.link_to {
            ensure!(known(sheet, target)? != id, "a topic cannot link to itself");
        }
        sheet.edit(id, |content| apply(update, content));
        let (start, due) = (sheet.content(id).start, sheet.content(id).due);
        ensure!(
            start.zip(due).is_none_or(|(start, due)| start <= due),
            "[{}] would be due before it starts",
            id.0
        );
        let _ = writeln!(out, "{}", describe(id, sheet.content(id)));
        out.push_str(&problem(&sheet.content(id).title));
        if let Some(problem) = note::problem(&sheet.content(id).note) {
            let _ = writeln!(out, "LaTeX in its note cannot be shown: {problem}");
        }
    }
    Ok(out)
}

fn apply(update: Update, content: &mut Content) {
    let set = |field: &mut String, value: Option<String>| {
        if let Some(value) = value {
            *field = value;
        }
    };
    set(&mut content.title, update.title);
    set(&mut content.note, update.note);
    if let Some(address) = update.link {
        content.set_address(address);
    }
    if let Some(topic) = update.link_to {
        let topic = TopicId(topic);
        content.link = Some(Target::Topic { topic });
    }
    if let Some(callouts) = update.callouts {
        set_callouts(content, callouts);
    }
    let day = |field: &mut Option<Date>, value: Option<Day>| {
        if let Some(Day(day)) = value {
            *field = day;
        }
    };
    day(&mut content.start, update.start);
    day(&mut content.due, update.due);
    if let Some(labels) = update.labels {
        content.labels = labels.into_iter().filter(|l| !l.is_empty()).collect();
    }
    let markers = &mut content.markers;
    match update.task {
        Some(Task::None) => markers.task = None,
        Some(Task::Todo) => markers.task = Some(false),
        Some(Task::Done) => markers.task = Some(true),
        None => {}
    }
    if let Some(priority) = update.priority {
        markers.priority = Some(priority).filter(|p| *p > 0);
    }
    if let Some(percent) = update.progress {
        markers.progress = Some((f32::from(percent) * 8. / 100.).round() as u8);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveTopics {
    topics: Vec<u64>,
    parent: u64,
    position: Option<usize>,
}

fn move_topics(sheet: &mut Sheet, args: MoveTopics) -> Result<String> {
    let parent = known(sheet, args.parent)?;
    let topics = all_known(sheet, &args.topics)?;
    // Out of the way first, so that positions count only the others.
    let mut after: Option<TopicId> = {
        let others = sheet.topic(parent).children.iter();
        let mut others = others.filter(|id| !topics.contains(id)).copied();
        match args.position {
            Some(0) => None,
            Some(position) => others.clone().nth(position - 1).or(others.last()),
            None => others.next_back(),
        }
    };
    for id in &topics {
        let index = after.and_then(|after| sheet.index_in_parent(after));
        let index = index.map_or(0, |index| index + 1);
        ensure!(
            sheet.move_to(*id, parent, index),
            "[{}] cannot be moved below [{}]",
            id.0,
            parent.0
        );
        after = Some(*id);
    }
    let children = sheet.topic(parent).children.iter();
    let order: Vec<String> = children.map(|id| format!("[{}]", id.0)).collect();
    Ok(format!(
        "[{}] now has the subtopics {}",
        parent.0,
        order.join(" ")
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteTopics {
    topics: Vec<u64>,
}

fn delete_topics(sheet: &mut Sheet, args: DeleteTopics) -> Result<String> {
    let topics = all_known(sheet, &args.topics)?;
    ensure!(
        !topics.contains(&sheet.root),
        "the central topic cannot be deleted"
    );
    let before = sheet.topics.len();
    for id in sheet.topmost(&topics) {
        sheet.remove(id);
    }
    Ok(format!("Deleted {} topics", before - sheet.topics.len()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConnectTopics {
    from: u64,
    to: u64,
    #[serde(default)]
    title: String,
}

fn connect_topics(sheet: &mut Sheet, args: ConnectTopics) -> Result<String> {
    let (from, to) = (known(sheet, args.from)?, known(sheet, args.to)?);
    ensure!(
        sheet.relate(from, to),
        "[{}] and [{}] cannot be connected, or already are",
        from.0,
        to.0
    );
    if let Some(line) = sheet.relationships.last_mut() {
        line.title = args.title;
    }
    Ok(format!("Connected [{}] to [{}]", from.0, to.0))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupTopics {
    topics: Vec<u64>,
    kind: Group,
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Group {
    Frame,
    Summary,
}

fn group_topics(sheet: &mut Sheet, args: GroupTopics) -> Result<String> {
    let topics = all_known(sheet, &args.topics)?;
    let range = sheet.sibling_range(&topics);
    let (parent, ..) = range.context("the topics do not have the same parent")?;
    match args.kind {
        Group::Frame => {
            sheet.add_boundary(&topics);
            let parent = sheet.topic_mut(parent).context("the parent is missing")?;
            if let Some(frame) = parent.boundaries.last_mut() {
                frame.title = args.title;
            }
            Ok("Added the frame".to_owned())
        }
        Group::Summary => {
            let id = sheet.add_summary(&topics, &args.title);
            let id = id.context("the summary could not be added")?;
            Ok(format!("Added the summary topic [{}]", id.0))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteDiagram {
    mermaid: String,
}

fn write_diagram(sheet: &mut Sheet, args: WriteDiagram) -> Result<String> {
    ensure!(
        sheet.is_diagram(),
        "this sheet is a mind map: use add_sheet to make a diagram"
    );
    let mut chart = Chart::read(&args.mermaid)?;
    let skipped = std::mem::take(&mut chart.skipped);
    chart.apply(sheet);
    let mut out = format!(
        "The diagram is now:\n```mermaid\n{}```\n",
        mermaid::text(sheet)
    );
    for id in sheet.shapes() {
        out.push_str(&problem(&sheet.content(id).title));
    }
    Ok(out + &left_out(&skipped))
}

/// Tells which lines of a Mermaid text have no effect.
pub fn left_out(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    format!("Not supported and left out:\n{}\n", lines.join("\n"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSheet {
    title: Option<String>,
    structure: Option<Structure>,
    theme: Option<String>,
}

fn set_sheet(sheet: &mut Sheet, args: SetSheet) -> Result<String> {
    ensure!(
        args.structure.is_none() || !sheet.is_diagram(),
        "a diagram has no structure; its direction is part of the Mermaid text"
    );
    if let Some(theme) = &args.theme {
        ensure!(
            THEMES.iter().any(|known| known.id == *theme),
            "there is no theme called {theme}"
        );
        sheet.own_theme = None;
    }
    sheet.title = args.title.unwrap_or(std::mem::take(&mut sheet.title));
    sheet.structure = args.structure.unwrap_or(sheet.structure);
    sheet.theme = args.theme.unwrap_or(std::mem::take(&mut sheet.theme));
    Ok("Changed the sheet".to_owned())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddSheet {
    title: String,
    outline: String,
}

fn add_sheet(document: &mut Document, args: AddSheet) -> Result<String> {
    let (sheet, skipped) = new_sheet(&args.title, &args.outline)?;
    document.sheets.push(sheet);
    let index = document.sheets.len() - 1;
    let read = ReadMap {
        topic: None,
        depth: None,
    };
    Ok(read_map(document, index, read)? + &left_out(&skipped))
}

/// A map from an outline, where several top items get a central topic above
/// them, or a diagram from Mermaid text with the lines left out.
pub fn new_sheet(title: &str, outline: &str) -> Result<(Sheet, Vec<String>)> {
    if is_diagram_text(outline) {
        let (mut sheet, skipped) = import::diagram(outline, title)?;
        sheet.title = title.to_owned();
        return Ok((sheet, skipped));
    }
    let mut trees = import::topics(outline)?;
    let tree = if trees.len() == 1 {
        trees.remove(0)
    } else {
        TopicTree::new(title).with(trees)
    };
    Ok((Sheet::from_tree(title, tree), Vec::new()))
}
