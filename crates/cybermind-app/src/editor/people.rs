//! Who else is in a shared map, what they have selected, and how the
//! connection is.

use std::collections::BTreeMap;

use cybermind_core::geometry::pt;
use cybermind_core::scene::{Stroke, TextRun};
use cybermind_core::{Color, Primitive, Rect, TopicId, font};
use cybermind_live::{Link, Presence, Role, topic_of};
use gpui::prelude::*;
use gpui::{Context, FontWeight, div, px};

use super::Editor;
use crate::ui::{Palette, Tooltip, chip, hsla};

/// Readable on light and dark maps, and none is that of the own selection.
const COLORS: [u32; 8] = [
    0xe5484d, 0xd6409f, 0x8e4ec6, 0x12a594, 0xad7f58, 0xf76b15, 0x46a758, 0x0091c2,
];
const MAX_SHOWN: usize = 5;

/// The same in every app, without anyone choosing it.
fn color(user: &str) -> Color {
    let sum = user
        .bytes()
        .fold(7_u32, |sum, byte| sum.wrapping_mul(31) ^ u32::from(byte));
    Color::hex(COLORS[sum as usize % COLORS.len()])
}

fn initials(name: &str) -> String {
    let words = name.split_whitespace();
    let letters = words.filter_map(|word| word.chars().find(|c| c.is_alphanumeric()));
    let letters: String = letters.take(2).flat_map(char::to_uppercase).collect();
    match letters.is_empty() {
        true => "?".to_owned(),
        false => letters,
    }
}

impl Editor {
    fn people(&self) -> &[Presence] {
        self.history.shared().map_or(&[], |live| live.people())
    }

    /// Frames with names around what others have selected.
    pub(super) fn overlay_people(&self, unit: f32, items: &mut Vec<Primitive>) {
        let sheet = self.current().id;
        // Several people can have the same topic.
        let mut labels: BTreeMap<TopicId, f32> = BTreeMap::new();
        for person in self.people() {
            let color = color(&person.user);
            let topics = person.selection.iter();
            let topics = topics.filter_map(|name| topic_of(name, sheet));
            for (index, id) in topics.enumerate() {
                let Some(rect) = self.shown.get(&id) else {
                    continue;
                };
                items.push(Primitive::Rect {
                    rect: rect.inflate(3. * unit, 3. * unit),
                    radius: 8. * unit.min(1.6) + 2.,
                    fill: None,
                    stroke: Stroke::solid(color, 2. * unit),
                });
                if index == 0 {
                    let used = labels.entry(id).or_default();
                    *used += label(&person.name, color, *rect, *used, unit, items);
                }
            }
        }
    }

    /// People with several windows are shown once.
    pub(super) fn render_people(&self, palette: Palette) -> Vec<gpui::AnyElement> {
        let mut people: Vec<&Presence> = Vec::new();
        for person in self.people() {
            if people.iter().all(|other| other.user != person.user) {
                people.push(person);
            }
        }
        let more = people.len().saturating_sub(MAX_SHOWN);
        let circle = |text: String, back, front| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(26.))
                .mr(px(3.))
                .rounded(px(13.))
                .bg(back)
                .text_color(front)
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
        };
        let shown = people.into_iter().take(MAX_SHOWN).map(|person| {
            let (back, name) = (color(&person.user), person.name.clone());
            let front = hsla(back.readable_text());
            circle(initials(&person.name), hsla(back), front)
                .id(gpui::SharedString::from(person.connection.clone()))
                .tooltip(move |_, cx| Tooltip::view(name.clone().into(), palette, cx))
                .into_any_element()
        });
        let mut shown: Vec<_> = shown.collect();
        if more > 0 {
            let more = circle(format!("+{more}"), palette.active, palette.text);
            shown.push(more.into_any_element());
        }
        shown
    }

    /// Says whether the server has everything. A click shows more.
    pub(super) fn connection_text(&self) -> Option<&'static str> {
        let live = self.history.shared()?;
        Some(match live.link() {
            Link::Over(_) => "Not shared any more",
            Link::SignedOut => "Signed out",
            Link::Offline if live.owes() => "Offline, changes are kept here",
            Link::Offline => "Offline",
            Link::Online if live.owes() => "Saving…",
            Link::Online if live.role() < Role::Editor => "View only",
            Link::Online if live.missing_files() > 0 => "Loading pictures…",
            Link::Online => "Saved",
        })
    }

    pub(super) fn render_connection(
        &self,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let shared = self.connection_text();
        let text = shared.or(self.sharing.api.as_ref().map(|_| "Share"))?;
        let is_fine = self
            .history
            .shared()
            .is_none_or(|live| live.link() == Link::Online);
        let button = chip("sharing", false, palette)
            .ml(px(6.))
            .mr(px(4.))
            .flex_none()
            .when(!is_fine, |chip| chip.border_color(palette.accent))
            .child(text);
        Some(button.on_click(cx.listener(|this, _, window, cx| {
            this.open_share_dialog(window, cx);
        })))
    }
}

/// A name above a topic, `after` others. Returns its width.
fn label(
    name: &str,
    back: Color,
    topic: Rect,
    after: f32,
    unit: f32,
    items: &mut Vec<Primitive>,
) -> f32 {
    let mut text: String = name.chars().take(24).collect();
    if text.trim().is_empty() {
        text = "?".to_owned();
    }
    let size = 11. * unit;
    let width = font::width(&text, size, true);
    let height = 16. * unit;
    let left = topic.x - 3. * unit + after;
    let rect = Rect::new(
        left,
        topic.y - 5. * unit - height,
        width + 10. * unit,
        height,
    );
    let at = pt(left + 5. * unit, rect.y + 12. * unit);
    items.push(Primitive::Rect {
        rect,
        radius: 4. * unit,
        fill: Some(back),
        stroke: None,
    });
    items.push(Primitive::Text(TextRun {
        at,
        text,
        size,
        bold: true,
        italic: false,
        strike: false,
        color: back.readable_text(),
        width,
    }));
    rect.w + 3. * unit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_of_all_kinds_of_names() {
        for (name, short) in [
            ("Ann Lee", "AL"),
            ("ben", "B"),
            ("Maria da Silva", "MD"),
            ("(Zoë)", "Z"),
            ("李 小龙", "李小"),
            ("", "?"),
            ("–", "?"),
        ] {
            assert_eq!(initials(name), short);
        }
    }
}
