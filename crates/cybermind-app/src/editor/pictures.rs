//! Images in topics: adding them, and decoding them for the screen.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use cybermind_core::{Blob, Layout, Picture, Point, Rect, Sheet, TopicId, TopicTree, picture};
use gpui::{AppContext, ClipboardEntry, ClipboardItem, Context, RenderImage, Task};

use super::drag::Drag;
use super::{Editor, Selection};
use crate::platform;

const EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff",
];

/// Pixels per side on the graphics card. Enough for a sharp image at normal
/// zoom, and little enough for maps with hundreds of them.
const PIXELS: u32 = 1280;

/// Where a new image goes.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    /// Into the topic, instead of the image it may have.
    On(TopicId),
    /// Into the topic if it has no image, else into a new subtopic.
    With(TopicId),
    /// Into a new shape of a diagram.
    Alone,
    /// Into a new floating topic. Browsers give no dropped files to do it with.
    #[cfg_attr(target_family = "wasm", expect(dead_code))]
    At(Point),
}

enum Slot {
    /// Dropping the task cancels it.
    Loading {
        _task: Task<()>,
    },
    Ready(Arc<RenderImage>),
    Broken,
}

/// Decoded images of the current sheet. Holding on to the data keeps its key
/// from being reused.
#[derive(Default)]
pub struct Images(HashMap<usize, (Blob, Slot)>);

impl Images {
    pub fn get(&self, data: &Blob) -> Option<Arc<RenderImage>> {
        match self.0.get(&data.key()) {
            Some((_, Slot::Ready(image))) => Some(image.clone()),
            _ => None,
        }
    }
}

fn for_screen(data: &Blob) -> Result<RenderImage> {
    let mut pixels = picture::decode(data, PIXELS)?;
    // The renderer expects blue first.
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(RenderImage::new(vec![image::Frame::new(pixels)]))
}

/// Dragging the corner of an image.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    id: TopicId,
    /// The image and the pointer when the drag began.
    area: Rect,
    from: Point,
    /// 1 when the corner is on the right, -1 on the left.
    side: f32,
    factor: f32,
}

impl Stretch {
    /// The image keeps its proportions, so only the way along its diagonal counts.
    fn follow(&mut self, at: Point) {
        let (w, h) = (self.area.w, self.area.h);
        let (dx, dy) = ((at.x - self.from.x) * self.side, at.y - self.from.y);
        self.factor = 1. + (dx * w + dy * h) / (w * w + h * h);
    }

    pub fn apply(&self, sheet: &mut Sheet) {
        sheet.edit(self.id, |content| {
            if let Some(image) = &mut content.image {
                image.scale(self.factor);
            }
        });
    }
}

impl Editor {
    /// The corner that changes the size of the image in the selected topic, and
    /// a drag from there. It is away from the parent, where the topic grows.
    pub(super) fn image_corner(&self) -> Option<(Stretch, Point)> {
        let [id] = *self.topics() else { return None };
        let node = self.layout.nodes.get(&id)?;
        let area = self.layout.boxes[&id].image_area(node.rect)?;
        let parent = node.parent.and_then(|id| self.layout.nodes.get(&id));
        let is_left = parent.is_some_and(|p| node.rect.center().x < p.rect.x);
        let (side, x) = if is_left {
            (-1., area.x)
        } else {
            (1., area.right())
        };
        let from = Point {
            x,
            y: area.bottom(),
        };
        let stretch = Stretch {
            id,
            area,
            from,
            side,
            factor: 1.,
        };
        Some((stretch, from))
    }

    /// Starts a drag from the corner of an image, if there is one at a point.
    pub(super) fn press_image_corner(&mut self, at: Point) -> bool {
        let reach = super::diagram::DOT_REACH / self.camera.zoom;
        let found = self.image_corner();
        let found = found.filter(|(_, corner)| corner.distance(at) < reach);
        if let Some((mut stretch, _)) = found {
            stretch.from = at;
            self.drag = Drag::Image(stretch);
        }
        found.is_some()
    }

    pub(super) fn image_stretched(
        &mut self,
        mut stretch: Stretch,
        at: Point,
        cx: &mut Context<Self>,
    ) {
        stretch.follow(at);
        self.drag = Drag::Image(stretch);
        let mut sheet = self.current().clone();
        stretch.apply(&mut sheet);
        let layout = Layout::compute(&sheet, sheet.look(), self.focus);
        self.show_layout(layout, true);
        if let Some(node) = self.layout.nodes.get(&stretch.id) {
            self.shown.insert(stretch.id, node.rect);
        }
        cx.notify();
    }

    /// Starts decoding images that are new on the sheet and lets go of others.
    pub(super) fn load_images(&mut self, cx: &mut Context<Self>) {
        let topics = self.current().topics.values();
        let images = topics.filter_map(|topic| topic.content.image.as_ref());
        let data: Vec<Blob> = images.map(|image| image.data.clone()).collect();
        let keys: HashSet<usize> = data.iter().map(Blob::key).collect();
        let gone = self.images.0.extract_if(|key, _| !keys.contains(key));
        for (_, (_, slot)) in gone {
            if let Slot::Ready(image) = slot {
                cx.drop_image(image, None);
            }
        }
        for data in data {
            self.images.0.entry(data.key()).or_insert_with(|| {
                let task = Self::decode_image(data.clone(), cx);
                (data, Slot::Loading { _task: task })
            });
        }
    }

    fn decode_image(data: Blob, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let source = data.clone();
            let decoded = cx.background_spawn(async move { for_screen(&source) });
            let slot = match decoded.await {
                Ok(image) => Slot::Ready(Arc::new(image)),
                Err(_) => Slot::Broken,
            };
            this.update(cx, |this, cx| {
                this.images.0.insert(data.key(), (data, slot));
                cx.notify();
            })
            .ok();
        })
    }

    /// Lets the user pick a file for the selected topic.
    pub(super) fn add_image(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.primary() else {
            return self.show_message("Select a topic for the image", cx);
        };
        let picked = platform::pick_file(cx, &EXTENSIONS);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| match picked {
                Ok(Some(file)) => this.place_image(file.bytes, Place::On(id), cx),
                Ok(None) => {}
                Err(error) => this.show_message(format!("{error:#}"), cx),
            })
            .ok();
        })
        .detach();
    }

    /// Prepares the file in the background, then puts it on the map.
    pub(super) fn place_image(&mut self, bytes: Vec<u8>, place: Place, cx: &mut Context<Self>) {
        let sheet = self.sheet;
        let prepared = cx.background_spawn(async move { Picture::new(bytes) });
        cx.spawn(async move |this, cx| {
            let prepared = prepared.await;
            this.update(cx, |this, cx| match prepared {
                // Topic ids mean something else on another sheet.
                Ok(_) if this.sheet != sheet => {
                    this.show_message("The image was not added: the sheet changed", cx)
                }
                Ok(picture) => this.insert_picture(picture, place, cx),
                Err(error) => this.show_message(format!("The image was not added: {error:#}"), cx),
            })
            .ok();
        })
        .detach();
    }

    fn insert_picture(&mut self, picture: Picture, place: Place, cx: &mut Context<Self>) {
        let sheet = self.current();
        let has_image = |id| sheet.content(id).image.is_some();
        let own_topic = |picture| {
            let mut topic = TopicTree::default();
            topic.content.image = Some(picture);
            topic
        };
        let in_diagram = sheet.is_diagram();
        let place = match place {
            // The hidden root cannot show it.
            Place::On(id) | Place::With(id) if in_diagram && id == sheet.root => Place::Alone,
            Place::With(id) if in_diagram && has_image(id) => Place::Alone,
            other => other,
        };
        let id = match place {
            Place::Alone => self.edit(cx, |sheet| sheet.append(sheet.root, own_topic(picture))),
            Place::On(id) | Place::With(id) if sheet.get(id).is_none() => return,
            Place::With(id) if has_image(id) => {
                self.edit(cx, |sheet| sheet.append(id, own_topic(picture)))
            }
            Place::On(id) | Place::With(id) => {
                self.edit(cx, |sheet| {
                    sheet.edit(id, |content| content.image = Some(picture));
                });
                id
            }
            Place::At(point) if in_diagram => self.edit(cx, |sheet| {
                super::diagram::put(sheet, sheet.root, point, own_topic(picture))
            }),
            Place::At(point) => self.edit(cx, |sheet| {
                sheet.insert_floating((point.x, point.y), own_topic(picture))
            }),
        };
        self.select(Selection::Topics(vec![id]), cx);
    }

    /// Returns whether the clipboard held an image. Text wins, because office
    /// programs add a picture of whatever text was copied.
    pub(super) fn paste_image(
        &mut self,
        item: Option<&ClipboardItem>,
        cx: &mut Context<Self>,
    ) -> bool {
        let entries = item.map(ClipboardItem::entries).unwrap_or_default();
        let has_text = entries
            .iter()
            .any(|entry| matches!(entry, ClipboardEntry::String(text) if !text.text().is_empty()));
        let image = entries.iter().find_map(|entry| match entry {
            ClipboardEntry::Image(image) if !has_text => Some(image.bytes.clone()),
            #[cfg(not(target_family = "wasm"))]
            ClipboardEntry::ExternalPaths(files) => {
                let file = platform::read_file(files.paths().first()?).ok()?;
                picture::is_picture(&file.bytes).then_some(file.bytes)
            }
            _ => None,
        });
        let found = image.is_some();
        if let Some(bytes) = image {
            let id = self.primary().unwrap_or(self.current().root);
            self.place_image(bytes, Place::With(id), cx);
        }
        found
    }
}
