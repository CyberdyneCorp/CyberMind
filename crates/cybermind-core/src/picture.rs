//! Pictures inside topics: recognising, preparing and decoding them.

use std::io::Cursor;

use anyhow::{Context, Result, bail, ensure};
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use resvg::{tiny_skia, usvg};
use serde::{Deserialize, Serialize};

use crate::blob::Blob;
use crate::export::SVG_OPTIONS;

/// Largest side of a picture on the map until the user or a file sets another.
const NEW_SIDE: f32 = 280.;
/// Pictures are shown between these widths and heights.
const SIDES: (f32, f32) = (12., 1600.);
/// New pictures with more pixels per side are scaled down before storing.
const MAX_STORED: u32 = 2048;
/// Files can claim any size; refuse what would exhaust memory.
const MAX_SIDE: u32 = 20_000;
const MAX_MEMORY: u64 = 400 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub data: Blob,
    /// Size on the map.
    pub width: f32,
    pub height: f32,
    /// Where an XMind file keeps it. Empty for pictures added here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

/// File types every browser, SVG viewer and XMind can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Svg,
}

impl Kind {
    pub fn of(bytes: &[u8]) -> Option<Kind> {
        match image::guess_format(bytes) {
            Ok(ImageFormat::Png) => Some(Kind::Png),
            Ok(ImageFormat::Jpeg) => Some(Kind::Jpeg),
            Ok(ImageFormat::Gif) => Some(Kind::Gif),
            Ok(ImageFormat::WebP) => Some(Kind::Webp),
            _ => is_svg(bytes).then_some(Kind::Svg),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Kind::Png => "png",
            Kind::Jpeg => "jpg",
            Kind::Gif => "gif",
            Kind::Webp => "webp",
            Kind::Svg => "svg",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Kind::Png => "image/png",
            Kind::Jpeg => "image/jpeg",
            Kind::Gif => "image/gif",
            Kind::Webp => "image/webp",
            Kind::Svg => "image/svg+xml",
        }
    }
}

fn is_svg(bytes: &[u8]) -> bool {
    let start = &bytes[..bytes.len().min(4096)];
    let start = String::from_utf8_lossy(start);
    start
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
        && start.contains("<svg")
}

/// Whether a file should become a picture on the map rather than be opened.
pub fn is_picture(bytes: &[u8]) -> bool {
    image::guess_format(bytes).is_ok() || is_svg(bytes)
}

impl Picture {
    /// Prepares a file the user picked, pasted or dropped: upright, not larger
    /// than useful, and in a format that works everywhere.
    pub fn new(bytes: Vec<u8>) -> Result<Picture> {
        let bytes = tidied(&bytes)?.unwrap_or(bytes);
        let (width, height) = natural_size(&bytes)?;
        let (width, height) = default_size(width, height);
        Ok(Picture {
            data: bytes.into(),
            width: width.clamp(SIDES.0, SIDES.1),
            height: height.clamp(SIDES.0, SIDES.1),
            source: String::new(),
        })
    }

    /// A picture from a file, at the size stated there. `None` when it cannot
    /// be shown.
    pub fn imported(
        data: Blob,
        source: String,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Option<Picture> {
        Kind::of(&data)?;
        let natural = natural_size(&data).ok()?;
        let ratio = natural.0 / natural.1;
        let positive = |side: Option<f32>| side.filter(|s| s.is_finite() && *s > 0.);
        let (width, height) = match (positive(width), positive(height)) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, width / ratio),
            (None, Some(height)) => (height * ratio, height),
            (None, None) => default_size(natural.0, natural.1),
        };
        Some(Picture {
            data,
            width: width.clamp(SIDES.0, SIDES.1),
            height: height.clamp(SIDES.0, SIDES.1),
            source,
        })
    }

    pub(crate) fn is_valid(&self) -> bool {
        let sides = SIDES.0..=SIDES.1;
        sides.contains(&self.width) && sides.contains(&self.height)
    }

    /// Resizes within limits, keeping the proportions.
    pub fn scale(&mut self, factor: f32) {
        let (short, long) = (self.width.min(self.height), self.width.max(self.height));
        let largest = (SIDES.1 / long).max(1.);
        let smallest = (SIDES.0 / short).min(1.);
        let factor = factor.clamp(smallest, largest);
        // Rounding can end just outside, and files with that do not open.
        self.width = (self.width * factor).clamp(SIDES.0, SIDES.1);
        self.height = (self.height * factor).clamp(SIDES.0, SIDES.1);
    }

    /// For embedding in SVG and HTML. Not every reader follows the rotation
    /// cameras store next to the pixels, so that is applied here.
    pub fn data_uri(&self) -> String {
        let kind = Kind::of(&self.data).unwrap_or(Kind::Png);
        let turned = turned_upright(&self.data, kind).map(Blob::from);
        let data = turned.as_ref().unwrap_or(&self.data);
        format!("data:{};base64,{}", kind.mime(), data.base64())
    }
}

/// The picture redone for storing, or `None` if the file is fine as it is.
fn tidied(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    let kind = Kind::of(bytes);
    if kind == Some(Kind::Svg) {
        return Ok(None);
    }
    let (decoder, orientation) = decoder(bytes)?;
    let (width, height) = decoder.dimensions();
    let fits = width.max(height) <= MAX_STORED;
    if kind.is_some() && fits && orientation == Orientation::NoTransforms {
        return Ok(None);
    }
    let picture = shrink(upright(decoder, orientation)?, MAX_STORED);
    encode(&picture, kind).map(Some)
}

fn turned_upright(bytes: &[u8], kind: Kind) -> Option<Vec<u8>> {
    if kind == Kind::Svg {
        return None;
    }
    let (decoder, orientation) = decoder(bytes).ok()?;
    if orientation == Orientation::NoTransforms {
        return None;
    }
    encode(&upright(decoder, orientation).ok()?, Some(kind)).ok()
}

fn decoder(bytes: &[u8]) -> Result<(impl ImageDecoder + '_, Orientation)> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader
        .into_decoder()
        .context("this image format is not supported")?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    decoder
        .set_limits(limits)
        .context("the image is too large")?;
    ensure!(
        decoder.total_bytes() <= MAX_MEMORY,
        "the image is too large"
    );
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Ok((decoder, orientation))
}

fn upright(decoder: impl ImageDecoder, orientation: Orientation) -> Result<DynamicImage> {
    let mut picture = DynamicImage::from_decoder(decoder).context("the image is damaged")?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

fn shrink(picture: DynamicImage, side: u32) -> DynamicImage {
    if picture.width().max(picture.height()) <= side {
        return picture;
    }
    picture.resize(side, side, image::imageops::FilterType::Triangle)
}

/// Photos stay JPEG files, everything else becomes a lossless PNG.
fn encode(picture: &DynamicImage, kind: Option<Kind>) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if kind == Some(Kind::Jpeg) {
        let pixels = picture.to_rgb8();
        pixels.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))?;
    } else {
        let pixels = picture.to_rgba8();
        pixels.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
    }
    Ok(bytes)
}

fn parse_svg(bytes: &[u8]) -> Result<usvg::Tree> {
    usvg::Tree::from_data(bytes, &SVG_OPTIONS).context("the SVG image is damaged")
}

/// Width and height the way the picture is meant to be seen.
fn natural_size(bytes: &[u8]) -> Result<(f32, f32)> {
    if is_svg(bytes) {
        let size = parse_svg(bytes)?.size();
        return Ok((size.width(), size.height()));
    }
    let (decoder, orientation) = decoder(bytes)?;
    let (width, height) = decoder.dimensions();
    ensure!(width > 0 && height > 0, "the image is empty");
    let sideways = matches!(
        orientation,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    );
    let (width, height) = (width as f32, height as f32);
    Ok(if sideways {
        (height, width)
    } else {
        (width, height)
    })
}

/// Size on the map when nobody has chosen one.
fn default_size(width: f32, height: f32) -> (f32, f32) {
    let scale = (NEW_SIDE / width.max(height)).min(1.);
    (width * scale, height * scale)
}

/// Pixels for the screen, upright, with at most `side` pixels per side.
pub fn decode(bytes: &[u8], side: u32) -> Result<RgbaImage> {
    if is_svg(bytes) {
        return draw_svg(bytes, side);
    }
    let (decoder, orientation) = decoder(bytes)?;
    Ok(shrink(upright(decoder, orientation)?, side).into_rgba8())
}

fn draw_svg(bytes: &[u8], side: u32) -> Result<RgbaImage> {
    let tree = parse_svg(bytes)?;
    let size = tree.size();
    let scale = side as f32 / size.width().max(size.height());
    let pixels = |length: f32| ((length * scale).round() as u32).clamp(1, side);
    let (width, height) = (pixels(size.width()), pixels(size.height()));
    let mut pixmap = tiny_skia::Pixmap::new(width, height).context("the image is too large")?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let straight = pixmap.pixels().iter().flat_map(|pixel| {
        let color = pixel.demultiply();
        [color.red(), color.green(), color.blue(), color.alpha()]
    });
    match RgbaImage::from_raw(width, height, straight.collect()) {
        Some(picture) => Ok(picture),
        None => bail!("the SVG image could not be drawn"),
    }
}
