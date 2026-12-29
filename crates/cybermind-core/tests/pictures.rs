//! Images inside topics.

use std::io::Cursor;

use cybermind_core::export::{Format, export};
use cybermind_core::picture::{self, Kind};
use cybermind_core::{import, *};
use image::{DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage};

/// Red on the left, blue on the right.
fn two_colors(width: u32, height: u32) -> DynamicImage {
    let color = |x, _| {
        Rgb(if x < width / 2 {
            [250, 0, 0]
        } else {
            [0, 0, 250]
        })
    };
    RgbImage::from_fn(width, height, color).into()
}

fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// A JPEG whose EXIF data says it has to be turned by 90 degrees.
fn turned_photo() -> Vec<u8> {
    let jpeg = encoded(&two_colors(80, 40), ImageFormat::Jpeg);
    let mut exif =
        b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
    let length = (exif.len() + 2) as u16;
    let mut bytes = jpeg[..2].to_vec();
    bytes.extend([0xff, 0xe1]);
    bytes.extend(length.to_be_bytes());
    bytes.append(&mut exif);
    bytes.extend(&jpeg[2..]);
    bytes
}

fn map_with(picture: Picture) -> Document {
    let mut topic = TopicTree::new("");
    topic.content.image = Some(picture);
    Document::from_sheet(Sheet::from_tree("x", TopicTree::new("Root").with([topic])))
}

#[test]
fn small_files_are_stored_as_they_are() {
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ] {
        let bytes = encoded(&two_colors(60, 30), format);
        let picture = Picture::new(bytes.clone()).unwrap();
        assert_eq!(&*picture.data, &bytes[..], "{format:?}");
        assert_eq!((picture.width, picture.height), (60., 30.));
    }
}

#[test]
fn large_turned_and_unusual_files_are_converted() {
    let picture = Picture::new(encoded(&two_colors(4000, 1000), ImageFormat::Jpeg)).unwrap();
    assert_eq!(Kind::of(&picture.data), Some(Kind::Jpeg));
    assert_eq!((picture.width, picture.height), (280., 70.));
    let stored = image::load_from_memory(&picture.data).unwrap();
    assert_eq!(stored.dimensions(), (2048, 512));

    let picture = Picture::new(turned_photo()).unwrap();
    assert_eq!((picture.width, picture.height), (40., 80.));
    let stored = image::load_from_memory(&picture.data).unwrap().to_rgb8();
    assert!(stored.get_pixel(20, 5)[0] > 200, "red is on top now");

    for format in [ImageFormat::Bmp, ImageFormat::Tiff] {
        let picture = Picture::new(encoded(&two_colors(20, 20), format)).unwrap();
        assert_eq!(Kind::of(&picture.data), Some(Kind::Png), "{format:?}");
    }
}

#[test]
fn tiny_and_very_wide_images_get_a_usable_size() {
    for (width, height) in [(1, 1), (8, 8), (3000, 4)] {
        let bytes = encoded(&two_colors(width, height), ImageFormat::Png);
        let document = map_with(Picture::new(bytes).unwrap());
        document.sheets[0].validate().unwrap();
    }
}

#[test]
fn an_imported_image_without_a_size_does_not_fill_the_map() {
    let bytes = encoded(&two_colors(1400, 700), ImageFormat::Png);
    let size = |width, height| {
        let picture = Picture::imported(bytes.clone().into(), String::new(), width, height);
        picture.map(|p| (p.width, p.height)).unwrap()
    };
    assert_eq!(size(None, None), (280., 140.));
    assert_eq!(size(Some(900.), None), (900., 450.));
}

#[test]
fn bad_files_are_errors() {
    let mut cut = encoded(&two_colors(60, 30), ImageFormat::Bmp);
    cut.truncate(100);
    let huge = b"<svg xmlns='http://www.w3.org/2000/svg' width='0' height='0'";
    for bytes in [&b"hello"[..], b"", b"\x89PNG\r\n\x1a\n", &cut, huge] {
        assert!(Picture::new(bytes.to_vec()).is_err());
    }
}

#[test]
fn an_svg_is_drawn_but_cannot_read_files() {
    let secret = std::env::temp_dir().join(format!("cybermind-{}.png", std::process::id()));
    std::fs::write(&secret, encoded(&two_colors(10, 10), ImageFormat::Png)).unwrap();
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='50'>\
         <rect width='10' height='50' fill='#00ff00'/>\
         <image x='50' width='50' height='50' href='{}'/></svg>",
        secret.display()
    );
    let pixels = picture::decode(svg.as_bytes(), 200);
    std::fs::remove_file(&secret).unwrap();
    let pixels = pixels.unwrap();
    assert_eq!(pixels.dimensions(), (200, 100));
    assert_eq!(pixels.get_pixel(5, 50).0, [0, 255, 0, 255]);
    assert_eq!(pixels.get_pixel(150, 50).0, [0, 0, 0, 0]);
}

#[test]
fn images_make_room_in_the_topic_and_reach_the_exports() {
    let bytes = encoded(&two_colors(200, 100), ImageFormat::Png);
    let document = map_with(Picture::new(bytes).unwrap());
    let sheet = &document.sheets[0];
    let layout = Layout::compute(sheet, Theme::by_id(""), None);
    let node = &layout.nodes[&sheet.topic(sheet.root).children[0]];
    // An untitled image has no empty line below it.
    assert!(node.rect.w >= 200. && (100. ..125.).contains(&node.rect.h));

    let text = |format| {
        let bytes = export(&document, 0, None, format).unwrap();
        String::from_utf8(bytes).unwrap()
    };
    assert!(text(Format::Svg).contains("href=\"data:image/png;base64,"));
    assert!(text(Format::Html).contains("<img src=\"data:image/png;base64,"));
    assert_eq!(text(Format::Text), "Root\n\tImage\n");

    let png = export(&document, 0, None, Format::Png).unwrap();
    let png = image::load_from_memory(&png).unwrap().to_rgb8();
    let count = |color: [u8; 3]| png.pixels().filter(|pixel| pixel.0 == color).count();
    // Exported at twice the size: 200 by 200 pixels of each colour.
    for color in [[250, 0, 0], [0, 0, 250]] {
        assert!((38_000..41_000).contains(&count(color)), "{}", count(color));
    }
    let pdf = export(&document, 0, None, Format::Pdf).unwrap();
    assert!(
        pdf.windows(14)
            .any(|w| w == b"/Subtype/Image" || w == b"/Subtype /Imag")
    );
}

#[test]
fn turned_photos_from_other_files_are_exported_upright() {
    let photo = Picture::imported(turned_photo().into(), String::new(), None, None).unwrap();
    assert_eq!((photo.width, photo.height), (40., 80.));
    let shown = picture::decode(&photo.data, 1000).unwrap();
    assert!(shown.get_pixel(20, 5)[0] > 200);
    let png = export(&map_with(photo), 0, None, Format::Png).unwrap();
    let png = image::load_from_memory(&png).unwrap().to_rgb8();
    let red = png
        .enumerate_pixels()
        .filter(|(.., p)| p[0] > 230 && p[2] < 30);
    let blue = png
        .enumerate_pixels()
        .filter(|(.., p)| p[2] > 230 && p[0] < 30);
    let lowest_red = red.map(|(_, y, _)| y).max().unwrap();
    let highest_blue = blue.map(|(_, y, _)| y).min().unwrap();
    assert!(lowest_red <= highest_blue + 4);
}

#[test]
fn images_survive_saving_and_xmind() {
    let bytes = encoded(&two_colors(60, 30), ImageFormat::Png);
    let document = map_with(Picture::new(bytes.clone()).unwrap());
    for (format, name) in [
        (Format::CyberMind, "a.cybermind"),
        (Format::XMind, "a.xmind"),
    ] {
        let file = export(&document, 0, None, format).unwrap();
        let back = import::open(name, &file).unwrap();
        let sheet = &back.sheets[0];
        let content = sheet.content(sheet.topic(sheet.root).children[0]);
        let image = content.image.as_ref().unwrap();
        assert_eq!(&*image.data, &bytes[..]);
        assert_eq!((image.width, image.height), (60., 30.));
    }
}

#[test]
fn undo_shares_image_data() {
    let bytes = encoded(&two_colors(60, 30), ImageFormat::Png);
    let mut history = History::new(map_with(Picture::new(bytes).unwrap()));
    let key = |history: &History| {
        let topics = &history.document().sheets[0].topics;
        let mut images = topics.values().filter_map(|t| t.content.image.as_ref());
        images.next().unwrap().data.key()
    };
    let before = key(&history);
    history.change(|document| document.sheets[0].title = "other".into());
    history.undo();
    assert_eq!(key(&history), before);
}

/// Rounding must not end outside the limits, or the file would not open again.
#[test]
fn a_map_opens_after_any_resizing() {
    let small = Picture::new(encoded(&two_colors(40, 20), ImageFormat::Png)).unwrap();
    let mut document = Document::from_sheet(Sheet::from_tree("Test", TopicTree::new("Root")));
    let root = document.sheets[0].root;
    for (side, factor) in (13..600).flat_map(|side| [(side, 1e9), (side, 1e-9)]) {
        let mut picture = small.clone();
        (picture.width, picture.height) = (side as f32 * 1.3, side as f32);
        picture.scale(factor);
        document.sheets[0].edit(root, |content| content.image = Some(picture));
        let json = document.to_json().unwrap();
        let opened = Document::from_json(&json);
        assert!(opened.is_ok(), "{side} {factor}: {:?}", opened.err());
    }
}
