//! Map files as tools see them: only inside the folders the user allowed.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use cybermind_core::export::{Format, export};
use cybermind_core::{Document, Sheet, import, tools};
use serde_json::{Value, json};

use crate::OpenMap;

/// Formats that keep everything and so can be changed in place.
const EDITABLE: [&str; 2] = ["cybermind", "xmind"];
const MOST_FILES: usize = 500;

pub struct Files {
    folders: Vec<PathBuf>,
    open: Option<Box<dyn OpenMap>>,
}

pub fn text(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

impl Files {
    pub fn new(folders: Vec<PathBuf>, open: Option<Box<dyn OpenMap>>) -> Result<Self> {
        let folders = folders.into_iter().map(|folder| {
            let known = folder.canonicalize();
            known.with_context(|| format!("the folder {} cannot be used", folder.display()))
        });
        Ok(Files {
            folders: folders.collect::<Result<_>>()?,
            open,
        })
    }

    pub fn guide(&self) -> String {
        let mut guide = tools::GUIDE.to_owned();
        if !self.folders.is_empty() {
            guide.push_str(" Map files can be used in these folders:");
            for folder in &self.folders {
                let _ = write!(guide, "\n{}", folder.display());
            }
        }
        guide
    }

    /// Always in the same order, so that clients can cache them.
    pub fn tools(&self) -> Vec<Value> {
        let file = json!({ "type": "string", "description": self.file_hint() });
        let tool = |name: &str, description: &str, schema: Value, changes: bool| {
            json!({
                "name": name, "description": description, "inputSchema": schema,
                "annotations": { "readOnlyHint": !changes, "openWorldHint": false },
            })
        };
        let mut all: Vec<Value> = tools::all()
            .into_iter()
            .map(|t| {
                let mut schema = t.schema;
                schema["properties"]["file"] = file.clone();
                if self.open.is_none() {
                    let required = schema["required"].as_array_mut();
                    required.expect("schemas list them").push("file".into());
                }
                tool(t.name, t.description, schema, t.changes)
            })
            .collect();
        if self.folders.is_empty() {
            return all;
        }
        let formats: Vec<&str> = Format::ALL.iter().map(|format| format.id()).collect();
        all.push(tool(
            "list_maps",
            "Lists the map files in the allowed folders.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
            false,
        ));
        all.push(tool(
            "create_map",
            "Creates a new map file from an outline. Does not replace existing files.",
            json!({
                "type": "object", "required": ["file", "outline"], "additionalProperties": false,
                "properties": {
                    "file": { "type": "string", "description": "New file, ending in .cybermind or .xmind." },
                    "outline": { "type": "string", "description": "Indented Markdown list whose single top item is the central topic, or Mermaid text (flowchart, stateDiagram-v2, erDiagram or classDiagram) for a diagram." },
                },
            }),
            true,
        ));
        all.push(tool(
            "export_map",
            "Converts a map to another format. Without `output`, text formats and PNG images are returned directly, which is a way to look at the map.",
            json!({
                "type": "object", "required": ["file", "format"], "additionalProperties": false,
                "properties": {
                    "file": { "type": "string", "description": "The map." },
                    "format": { "type": "string", "enum": formats },
                    "sheet": { "type": "integer", "minimum": 1, "description": "Number of the sheet. Left out: the first." },
                    "output": { "type": "string", "description": "New file to write. Does not replace existing files." },
                },
            }),
            true,
        ));
        all
    }

    fn file_hint(&self) -> String {
        match (&self.open, self.folders.is_empty()) {
            (Some(_), true) => {
                "Leave this out: only the map open in the CyberMind app can be used."
            }
            (Some(_), false) => {
                "Path of the map file. Left out: the map open in the CyberMind app."
            }
            (None, _) => {
                "Path of the map file. Files other than .cybermind and .xmind can only be read."
            }
        }
        .to_owned()
    }

    pub fn call(&self, name: &str, args: Value) -> Result<Value> {
        let mut args = args;
        match name {
            "list_maps" => return self.list().map(text),
            "create_map" => return self.create(&args).map(text),
            "export_map" => return self.export(&args),
            _ => {}
        }
        let arguments = args
            .as_object_mut()
            .context("arguments must be an object")?;
        let file = arguments.remove("file").filter(|file| !file.is_null());
        let Some(file) = file else {
            let open = self.open.as_ref().context("`file` is missing")?;
            return open.call(name, args).map(text);
        };
        let path = self.existing(file.as_str().context("`file` must be a text")?)?;
        let mut document = read(&path)?;
        let before = document.clone();
        let answer = tools::call(&mut document, 0, name, args)?;
        if document != before {
            write(&path, &document)?;
        }
        Ok(text(answer))
    }

    fn list(&self) -> Result<String> {
        let mut found = Vec::new();
        for folder in &self.folders {
            collect(folder, 0, &mut found);
        }
        if found.is_empty() {
            return Ok("There are no maps yet.".to_owned());
        }
        found.sort();
        let more = found.len() >= MOST_FILES;
        let mut out: String = found.iter().map(|p| format!("{}\n", p.display())).collect();
        if more {
            out.push_str("… and possibly more\n");
        }
        Ok(out)
    }

    fn create(&self, args: &Value) -> Result<String> {
        let file = args["file"].as_str().context("`file` is missing")?;
        let outline = args["outline"].as_str().context("`outline` is missing")?;
        let path = self.new_file(file)?;
        ensure!(
            editable(&path),
            "new maps must end in .cybermind or .xmind; use export_map for other formats"
        );
        let title = path.file_stem().unwrap_or_default().to_string_lossy();
        let (sheet, skipped) = tools::new_sheet(&title, outline)?;
        let mut document = Document::from_sheet(sheet);
        write(&path, &document)?;
        let shown = tools::call(&mut document, 0, "read_map", json!({}))?;
        let skipped = tools::left_out(&skipped);
        Ok(format!("Created {}\n{shown}{skipped}", path.display()))
    }

    fn export(&self, args: &Value) -> Result<Value> {
        let file = args["file"].as_str().context("`file` is missing")?;
        let format = args["format"].as_str().and_then(Format::by_id);
        let format = format.context("this format is not known")?;
        let sheet = args["sheet"].as_u64().unwrap_or(1) as usize;
        let sheet = sheet.checked_sub(1).context("sheets start at 1")?;
        let document = read(&self.existing(file)?)?;
        let bytes = export(&document, sheet, None, format)?;
        if let Some(output) = args["output"].as_str() {
            let path = self.new_file(output)?;
            replace(&path, &bytes)?;
            return Ok(text(format!("Wrote {}", path.display())));
        }
        if format.extension() == "png" {
            let data = BASE64_STANDARD.encode(bytes);
            return Ok(json!({ "type": "image", "data": data, "mimeType": "image/png" }));
        }
        ensure!(format.is_text(), "this format needs an `output` file");
        Ok(text(String::from_utf8(bytes)?))
    }

    // ---- paths ---------------------------------------------------------

    fn existing(&self, file: &str) -> Result<PathBuf> {
        let path = self.absolute(file)?;
        let real = path.canonicalize();
        let real = real.with_context(|| format!("there is no file {file}"))?;
        self.allowed(&real)?;
        Ok(real)
    }

    fn new_file(&self, file: &str) -> Result<PathBuf> {
        let path = self.absolute(file)?;
        let name = path.file_name().context("the file has no name")?;
        let folder = path.parent().context("the file has no folder")?;
        let folder = folder.canonicalize();
        let real = folder
            .with_context(|| format!("the folder of {file} does not exist"))?
            .join(name);
        self.allowed(&real)?;
        // Also refuses links that point nowhere, which would be followed.
        ensure!(
            real.symlink_metadata().is_err(),
            "{file} exists already and is not replaced"
        );
        Ok(real)
    }

    /// Relative paths start in the first folder.
    fn absolute(&self, file: &str) -> Result<PathBuf> {
        let first = self.folders.first();
        let first = first.context("the user has not allowed any folder")?;
        Ok(first.join(file))
    }

    /// `path` must have its links resolved.
    fn allowed(&self, path: &Path) -> Result<()> {
        if self.folders.iter().any(|folder| path.starts_with(folder)) {
            return Ok(());
        }
        bail!("{} is outside the allowed folders", path.display())
    }
}

fn extension(path: &Path) -> String {
    let extension = path.extension().unwrap_or_default();
    extension.to_string_lossy().to_ascii_lowercase()
}

fn editable(path: &Path) -> bool {
    EDITABLE.contains(&extension(path).as_str())
}

/// Looks for maps without following links or entering hidden folders.
fn collect(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    const SKIPPED: [&str; 2] = ["node_modules", "target"];
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if found.len() >= MOST_FILES || name.starts_with('.') {
            continue;
        }
        if kind.is_dir() && depth < 8 && !SKIPPED.contains(&&*name) {
            collect(&path, depth + 1, found);
        } else if kind.is_file() && editable(&path) {
            found.push(path);
        }
    }
}

fn read(path: &Path) -> Result<Document> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let bytes = std::fs::read(path)?;
    import::open(&name, &bytes).with_context(|| format!("{name} cannot be read"))
}

fn write(path: &Path, document: &Document) -> Result<()> {
    let format = match extension(path).as_str() {
        "cybermind" => Format::CyberMind,
        "xmind" => {
            ensure!(
                !document.sheets.iter().any(Sheet::is_diagram),
                ".xmind files cannot keep diagrams; create a .cybermind map instead"
            );
            Format::XMind
        }
        other => bail!(
            ".{other} files can only be read, because they do not keep everything; create a .cybermind map instead"
        ),
    };
    replace(path, &export(document, 0, None, format)?)
}

/// In one step, so that nobody ever sees half a file.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    let partial = PathBuf::from(partial);
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, path))
        .with_context(|| format!("{} cannot be written", path.display()))
}
