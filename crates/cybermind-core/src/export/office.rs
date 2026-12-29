//! Word documents and PowerPoint presentations.
//!
//! Both are zip archives of XML files, in which `.rels` files give short names
//! (`rId1`) to other files and web links.

mod docx;
mod pptx;

use std::collections::HashMap;
use std::io::{Cursor, Write};

use anyhow::Result;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::xml_escape;
use crate::blob::Blob;
use crate::color::Color;
use crate::math::{self, Formula, Piece};
use crate::note;
use crate::picture::{Kind, Picture};

pub use docx::docx;
pub use pptx::pptx;

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const DOCUMENT_RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// Office measures pictures in these; a pixel is 1/96 inch.
fn emu(pixels: f32) -> i64 {
    (f64::from(pixels) * 9525.).round() as i64
}

#[derive(Default)]
struct Package {
    files: Vec<(String, Vec<u8>)>,
    /// Content types of the XML parts.
    types: String,
    /// Paths of pictures by the address of their data.
    pictures: HashMap<usize, String>,
}

impl Package {
    /// `kind` is the end of the content type.
    fn part(&mut self, path: &str, kind: &str, xml: String) {
        let kind = format!("application/vnd.openxmlformats-{kind}+xml");
        self.types += &format!("<Override PartName=\"/{path}\" ContentType=\"{kind}\"/>");
        self.files
            .push((path.to_owned(), (HEAD.to_owned() + &xml).into_bytes()));
    }

    fn rels(&mut self, path: &str, rels: &Rels) {
        let list = &rels.xml;
        let xml = format!("{HEAD}<Relationships xmlns=\"{PACKAGE_RELS}\">{list}</Relationships>");
        self.files.push((path.to_owned(), xml.into_bytes()));
    }

    /// Adds a picture and returns its path below the folder of the document.
    fn picture(&mut self, folder: &str, data: &Blob) -> Option<String> {
        if let Some(path) = self.pictures.get(&data.key()) {
            return Some(path.clone());
        }
        // Office cannot show the others.
        let (extension, bytes) = match Kind::of(data)? {
            kind @ (Kind::Png | Kind::Jpeg | Kind::Gif) => (kind.extension(), data.to_vec()),
            _ => ("png", as_png(data)?),
        };
        let path = format!("media/image{}.{extension}", self.pictures.len() + 1);
        self.files.push((format!("{folder}/{path}"), bytes));
        self.pictures.insert(data.key(), path.clone());
        Some(path)
    }

    fn finish(self, properties: &str) -> Result<Vec<u8>> {
        let types = format!(
            "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
             <Default Extension=\"png\" ContentType=\"image/png\"/>\
             <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\
             <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\
             <Default Extension=\"gif\" ContentType=\"image/gif\"/>\
             <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>{}</Types>",
            self.types
        );
        let title = xml_escape(properties);
        let core = format!(
            "{HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
             xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{title}</dc:title></cp:coreProperties>"
        );
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            // The default needs a clock, which wasm does not have.
            .last_modified_time(zip::DateTime::default());
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        let first = [
            ("[Content_Types].xml".to_owned(), types.into_bytes()),
            ("docProps/core.xml".to_owned(), core.into_bytes()),
        ];
        for (name, bytes) in first.iter().chain(&self.files) {
            archive.start_file(name.as_str(), options)?;
            archive.write_all(bytes)?;
        }
        Ok(archive.finish()?.into_inner())
    }
}

/// Names for what one part refers to.
#[derive(Default)]
struct Rels {
    xml: String,
    count: usize,
}

impl Rels {
    fn add(&mut self, kind: &str, target: &str) -> String {
        self.entry(&format!("{DOCUMENT_RELS}/{kind}"), target, "")
    }

    fn web(&mut self, address: &str) -> String {
        let kind = format!("{DOCUMENT_RELS}/hyperlink");
        self.entry(&kind, address, " TargetMode=\"External\"")
    }

    fn entry(&mut self, kind: &str, target: &str, more: &str) -> String {
        self.count += 1;
        let id = format!("rId{}", self.count);
        let target = xml_escape(target);
        self.xml +=
            &format!("<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{target}\"{more}/>");
        id
    }

    /// The names that every package begins with.
    fn root(document: &str) -> Rels {
        let mut rels = Rels::default();
        rels.add("officeDocument", document);
        rels.entry(
            "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
            "docProps/core.xml",
            "",
        );
        rels
    }
}

fn as_png(data: &Blob) -> Option<Vec<u8>> {
    let pixels = crate::picture::decode(data, 1600).ok()?;
    let mut bytes = Cursor::new(Vec::new());
    pixels.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}

/// Text or a formula, with its formatting.
enum Part {
    Text(note::Span),
    Formula(Formula, note::Span),
}

fn title_parts(title: &str) -> Vec<Part> {
    let pieces = math::pieces(title).into_iter();
    let parts = pieces.map(|piece| match piece {
        Piece::Text(text) => part(note::Span {
            content: math::plain(text),
            ..Default::default()
        }),
        Piece::Math(math) => part(note::Span {
            content: math.source.to_owned(),
            math: true,
            ..Default::default()
        }),
    });
    parts.collect()
}

fn part(span: note::Span) -> Part {
    let formula = match math::pieces(&span.content)[..] {
        [Piece::Math(math)] if span.math => Formula::new(math).ok(),
        _ => None,
    };
    match formula {
        Some(formula) => Part::Formula(formula, span),
        None => Part::Text(span),
    }
}

/// A formula as a picture for text of `size` pixels.
fn formula_picture(formula: &Formula, size: f32, color: Color) -> Option<Picture> {
    let png = super::formula_png(formula, size, color).ok()?;
    Some(Picture {
        data: png.into(),
        width: formula.width * size,
        height: (formula.ascent + formula.descent) * size,
        source: String::new(),
    })
}

/// `RRGGBB`.
fn rgb(color: Color) -> String {
    color.rgb_hex().trim_start_matches('#').to_uppercase()
}
