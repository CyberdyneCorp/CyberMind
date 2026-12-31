//! Icons compiled into the binary, so there is nothing to install or fetch.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

pub struct Assets;

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("icons/", $name, ".svg"), include_bytes!(concat!("../assets/icons/", $name, ".svg")))),*
        ];
    };
}

icons!(
    "arrow-right-left",
    "arrow-up",
    "bold",
    "bookmark",
    "boxes",
    "braces",
    "brain-circuit",
    "chart-gantt",
    "check",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "chevrons-left",
    "chevrons-right",
    "circle-plus",
    "code",
    "columns-3",
    "command",
    "copy",
    "corner-down-right",
    "crosshair",
    "database",
    "download",
    "eraser",
    "file-plus",
    "file-text",
    "flag",
    "focus",
    "folder-open",
    "heading",
    "image",
    "italic",
    "keyboard",
    "layout-grid",
    "link",
    "list",
    "list-plus",
    "map",
    "maximize",
    "menu",
    "message-square",
    "message-square-plus",
    "minus",
    "monitor",
    "moon",
    "notebook-pen",
    "palette",
    "panel-left",
    "panel-right",
    "paperclip",
    "pause",
    "pencil",
    "play",
    "plus",
    "pointer",
    "redo-2",
    "refresh-cw",
    "save",
    "search",
    "settings-2",
    "share-2",
    "sigma",
    "sparkles",
    "spline",
    "square",
    "square-check",
    "square-dashed",
    "square-kanban",
    "star",
    "strikethrough",
    "trash",
    "undo-2",
    "wand-sparkles",
    "workflow",
    "x",
);

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let icon = ICONS.iter().find(|(name, _)| *name == path);
        Ok(icon.map(|(_, data)| Cow::Borrowed(*data)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let names = ICONS.iter().map(|(name, _)| *name);
        Ok(names
            .filter(|name| name.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing icon is only an empty button, which nobody reports.
    #[test]
    fn every_icon_is_compiled_in() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons");
        for file in std::fs::read_dir(folder).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            let known = Assets.load(&format!("icons/{name}")).unwrap().is_some();
            assert!(
                known || !name.ends_with(".svg"),
                "{name} is not in the list"
            );
        }
    }
}
