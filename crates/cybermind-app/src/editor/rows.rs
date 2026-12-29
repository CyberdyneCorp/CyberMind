//! Editing the attributes of entities and the members of classes.

use cybermind_core::diagram::{Access, Key, Kind, Row, Scope};
use cybermind_core::{Point, TopicId};
use gpui::{Context, Div, SharedString, Window, prelude::*};

use super::{Editor, Selection};
use crate::commands::Command;
use crate::ui::{Palette, chip, row, section};

impl Editor {
    pub(super) fn kind(&self) -> Option<Kind> {
        self.current().diagram.map(|diagram| diagram.kind)
    }

    /// The row of a shape at a point.
    pub(super) fn row_at(&self, id: TopicId, at: Point) -> Option<usize> {
        let measured = self.layout.boxes.get(&id)?;
        measured.row_at(self.layout.nodes.get(&id)?.rect, at)
    }

    /// Whether the shape, or a row of it, is all that is selected.
    pub(super) fn is_opened(&self, id: TopicId) -> bool {
        match &self.selection {
            Selection::Row(own, _) => *own == id,
            Selection::Topics(ids) => ids[..] == [id],
            _ => false,
        }
    }

    /// Adds a row after the selected one, or at the end, and starts typing.
    pub(super) fn add_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kind = self.kind().unwrap_or_default();
        let (id, index) = match (&self.selection, self.primary()) {
            (Selection::Row(id, index), _) => (*id, index + 1),
            (_, Some(id)) => (id, self.current().content(id).rows.len()),
            _ => return self.show_message("Select a shape for the row", cx),
        };
        if self.current().shape_of(id) != kind.shape() {
            return self.show_message("This shape has no rows", cx);
        }
        let text = match kind {
            Kind::Entity => "string name",
            _ => "+name",
        };
        self.edit(cx, |sheet| {
            sheet.edit(id, |content| {
                content.rows.insert(index, Row::parse(kind, text))
            });
        });
        self.select(Selection::Row(id, index), cx);
        self.edit_caption(window, cx);
    }

    fn edit_row(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Row)) {
        if let Selection::Row(id, index) = self.selection {
            self.edit(cx, |sheet| {
                sheet.edit(id, |content| change(&mut content.rows[index]));
            });
        }
    }

    pub(super) fn type_row(&mut self, text: &str, cx: &mut Context<Self>) {
        let kind = self.kind().unwrap_or_default();
        if let Selection::Row(id, index) = self.selection {
            let key = format!("row:{}:{index}", id.0);
            let row = Row::parse(kind, text);
            self.edit_merged(&key, cx, |sheet| {
                sheet.edit(id, |content| content.rows[index] = row);
            });
        }
    }

    pub(super) fn delete_row(&mut self, id: TopicId, index: usize, cx: &mut Context<Self>) {
        self.edit(cx, |sheet| {
            sheet.edit(id, |content| drop(content.rows.remove(index)));
        });
        let left = self.current().content(id).rows.len();
        self.select(
            match left {
                0 => Selection::Topics(vec![id]),
                _ => Selection::Row(id, index.min(left - 1)),
            },
            cx,
        );
    }

    /// Commands that mean something else while a row is selected. Returns
    /// whether that was all.
    pub(super) fn run_on_row(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Selection::Row(id, index) = self.selection else {
            return false;
        };
        match command {
            Command::Up | Command::Down => {
                let next = self.row_beside(id, index, command == Command::Down);
                self.select(next.unwrap_or(Selection::Topics(vec![id])), cx);
            }
            Command::MoveUp | Command::MoveDown => {
                let next = self.row_beside(id, index, command == Command::MoveDown);
                if let Some(Selection::Row(_, other)) = next {
                    self.edit(cx, |sheet| {
                        sheet.edit(id, |content| content.rows.swap(index, other));
                    });
                    self.select(Selection::Row(id, other), cx);
                }
            }
            Command::AddSibling => self.add_row(window, cx),
            Command::EditTitle => self.edit_caption(window, cx),
            Command::Left | Command::Right | Command::AddChild => {
                self.select_topic(id, cx);
                return false;
            }
            _ => return false,
        }
        true
    }

    /// The next row as they are shown: classes have fields before methods.
    fn row_beside(&self, id: TopicId, index: usize, below: bool) -> Option<Selection> {
        let rect = self.layout.nodes.get(&id)?.rect;
        let measured = self.layout.boxes.get(&id)?;
        let top = |index: usize| Some(measured.row_area(rect, index)?.y);
        let own = top(index)?;
        let count = self.current().content(id).rows.len();
        let others = (0..count).filter_map(|index| Some((index, top(index)?)));
        let others = others.filter(|(_, top)| if below { *top > own } else { *top < own });
        let closest = others.min_by(|a, b| (a.1 - own).abs().total_cmp(&(b.1 - own).abs()));
        closest.map(|(index, _)| Selection::Row(id, index))
    }

    // ---- inspector -----------------------------------------------------

    /// What a row says apart from its text.
    pub(super) fn row_sections(&self, palette: Palette, cx: &Context<Self>) -> Vec<Div> {
        let Selection::Row(id, index) = self.selection else {
            return Vec::new();
        };
        let current = &self.current().content(id).rows[index];
        let hint = |text: &'static str| gpui::div().text_color(palette.muted).child(text);
        let commands = [Command::AddRow, Command::MoveUp, Command::MoveDown];
        let commands = commands.map(|command| self.command_button(command, palette, cx));
        let commands = row().children(commands);
        if self.kind() == Some(Kind::Entity) {
            let keys = Key::ALL.map(|key| {
                chip(key.name(), current.has_key(key), palette)
                    .child(key.name())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_row(cx, |row| row.toggle_key(key));
                    }))
            });
            return vec![
                hint("Type, name, keys (PK, FK, UK) and a \"comment\""),
                section("Keys", palette).child(row().children(keys)),
                commands,
            ];
        }
        let access = Access::ALL.map(|access| {
            let on = current.access == Some(access);
            let name = SharedString::from(format!("{} {}", access.sign(), access.name()));
            chip(access.name(), on, palette)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_row(cx, |row| row.access = (!on).then_some(access));
                }))
        });
        let scopes = Scope::ALL.map(|scope| {
            let on = current.scope == Some(scope);
            chip(scope.name(), on, palette)
                .child(scope.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_row(cx, |row| row.scope = (!on).then_some(scope));
                }))
        });
        vec![
            hint("A field such as +int size, or a method such as +pay(amount) bool"),
            section("Access", palette).child(row().children(access)),
            section("Scope", palette).child(row().children(scopes)),
            commands,
        ]
    }
}
