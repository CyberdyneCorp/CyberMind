use std::fmt::Write;

use anyhow::Result;

use super::{Package, Part, Rels, emu, formula_picture, part, rgb, title_parts};
use crate::color::Color;
use crate::date;
use crate::export::{below, one_line, png, render, roots, web_link, xml_escape};
use crate::model::{Content, Sheet, TopicId};
use crate::note::{self, Kind, Span};
use crate::picture::Picture;
use crate::target::Target;

/// Topics up to this depth are headings, the rest is a nested list.
const HEADINGS: usize = 3;
/// Between the margins of the page, in pixels.
const PAGE: (f32, f32) = (624., 820.);
const TEXT: f32 = 14.6;

const SPACES: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
    xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

/// A document with the map as a picture, headings, lists and notes.
pub fn docx(sheet: &Sheet, root: TopicId) -> Result<Vec<u8>> {
    let mut writer = Writer {
        sheet,
        package: Package::default(),
        rels: Rels::default(),
        body: String::new(),
        pictures: 0,
    };
    writer.rels.add("styles", "styles.xml");
    writer.rels.add("numbering", "numbering.xml");
    let focus = Some(root).filter(|root| *root != sheet.root);
    let scene = render(sheet, focus);
    for (index, id) in roots(sheet, root).into_iter().enumerate() {
        writer.topic(id, index.min(1));
        if index == 0 {
            let size = scene.bounds();
            let map = Picture {
                data: png(&scene, 2.)?.into(),
                width: size.w + 80.,
                height: size.h + 80.,
                source: String::new(),
            };
            // After the title.
            let map = writer.picture(&map, "Map", 0.);
            let map = format!("<w:p>{map}</w:p>");
            let after_title = writer.body.find("</w:p>").map_or(0, |at| at + 6);
            writer.body.insert_str(after_title, &map);
        }
    }

    let Writer {
        mut package,
        rels,
        body,
        ..
    } = writer;
    let main = format!(
        "<w:document {SPACES}><w:body>{body}<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/>\
         <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>\
         </w:sectPr></w:body></w:document>"
    );
    let kind = "officedocument.wordprocessingml";
    package.part("word/document.xml", &format!("{kind}.document.main"), main);
    package.part("word/styles.xml", &format!("{kind}.styles"), styles(sheet));
    package.part(
        "word/numbering.xml",
        &format!("{kind}.numbering"),
        numbering(),
    );
    package.rels("word/_rels/document.xml.rels", &rels);
    package.rels("_rels/.rels", &Rels::root("word/document.xml"));
    package.finish(&one_line(sheet.content(root).caption()))
}

struct Writer<'a> {
    sheet: &'a Sheet,
    package: Package,
    rels: Rels,
    body: String,
    pictures: usize,
}

impl Writer<'_> {
    fn topic(&mut self, id: TopicId, depth: usize) {
        let content = self.sheet.content(id);
        let is_heading = depth <= HEADINGS;
        let level = depth.saturating_sub(HEADINGS + 1).min(8);
        let style = match depth {
            0 => "<w:pStyle w:val=\"Title\"/>".to_owned(),
            1..=HEADINGS => format!("<w:pStyle w:val=\"Heading{depth}\"/>"),
            _ => list_item(1, level),
        };
        let size = [37., 24., 20., 17.].get(depth).copied().unwrap_or(TEXT);
        let title = self.title(content, size, is_heading);
        let bookmark = format!(
            "<w:bookmarkStart w:id=\"{0}\" w:name=\"t{0}\"/><w:bookmarkEnd w:id=\"{0}\"/>",
            id.0
        );
        let _ = write!(
            self.body,
            "<w:p><w:pPr>{style}</w:pPr>{bookmark}{title}</w:p>"
        );
        let indent = if is_heading { 0 } else { (level + 1) * 360 };
        self.details(content, indent);
        for child in below(self.sheet, id) {
            self.topic(child, depth + 1);
        }
    }

    fn title(&mut self, content: &Content, size: f32, is_heading: bool) -> String {
        let task = content.markers.task;
        let mut runs = String::new();
        if let Some(done) = task {
            runs += &run(if done { "☑ " } else { "☐ " }, "");
        }
        let mut title = String::new();
        for part in title_parts(content.caption()) {
            title += &self.part(&part, size, |style| {
                style.strike |= content.style.strike || task == Some(true);
                style.italic |= content.style.italic;
                style.bold |= !is_heading && content.style.bold == Some(true);
            });
        }
        runs += &match &content.link {
            Some(Target::Address(address)) => match web_link(address) {
                Some(address) => {
                    let id = self.rels.web(address);
                    format!("<w:hyperlink r:id=\"{id}\">{title}</w:hyperlink>")
                }
                None => title,
            },
            Some(Target::Topic { topic }) => {
                format!(
                    "<w:hyperlink w:anchor=\"t{}\">{title}</w:hyperlink>",
                    topic.0
                )
            }
            _ => title,
        };
        let mut facts: Vec<String> = Vec::new();
        facts.extend(date::range_text(content.start, content.due));
        facts.extend(content.markers.priority.map(|p| format!("P{p}")));
        facts.extend(content.labels.iter().cloned());
        if !facts.is_empty() {
            let text = format!("   {}", facts.join(" · "));
            runs += &run(&text, "<w:color w:val=\"7A7F8A\"/><w:sz w:val=\"18\"/>");
        }
        runs
    }

    /// Image, callouts and note.
    fn details(&mut self, content: &Content, indent: usize) {
        let margin = format!("<w:ind w:left=\"{indent}\"/>");
        if let Some(image) = &content.image {
            let image = self.picture(image, content.caption(), 0.);
            let _ = write!(self.body, "<w:p><w:pPr>{margin}</w:pPr>{image}</w:p>");
        }
        for callout in &content.callouts {
            let parts = title_parts(&callout.title);
            let parts = parts.iter().map(|part| self.part(part, TEXT, |_| {}));
            let text: String = parts.collect();
            let _ = write!(
                self.body,
                "<w:p><w:pPr><w:pStyle w:val=\"Callout\"/>{margin}</w:pPr>{text}</w:p>"
            );
        }
        for block in note::parse(&content.note) {
            let (style, bold) = match block.kind {
                Kind::Bullet(depth) => (list_item(1, depth), false),
                // Typed numbers stay as they are, so lists need no counting.
                Kind::Number(depth, _) => {
                    let left = indent + (depth + 1) * 360;
                    let style = format!("<w:ind w:left=\"{left}\" w:hanging=\"360\"/>");
                    (style, false)
                }
                Kind::Quote | Kind::Code => {
                    (format!("<w:ind w:left=\"{}\"/>", indent + 360), false)
                }
                Kind::Heading(_) => (margin.clone(), true),
                Kind::Paragraph => (margin.clone(), false),
            };
            let mut text = match block.kind {
                Kind::Number(_, number) => run(&format!("{number}. "), ""),
                _ => String::new(),
            };
            for span in block.spans {
                let link = span.link.clone();
                let run = self.part(&part(span), TEXT, |style| style.bold |= bold);
                text += &match link.as_deref().and_then(web_link) {
                    Some(address) => {
                        let id = self.rels.web(address);
                        format!("<w:hyperlink r:id=\"{id}\">{run}</w:hyperlink>")
                    }
                    None => run,
                };
            }
            let _ = write!(self.body, "<w:p><w:pPr>{style}</w:pPr>{text}</w:p>");
        }
    }

    fn part(&mut self, part: &Part, size: f32, more: impl Fn(&mut note::Style)) -> String {
        match part {
            Part::Text(span) => {
                let mut style = span.style;
                more(&mut style);
                run(&span.content, &properties(style, span))
            }
            Part::Formula(formula, span) => {
                let ink = Color::hex(0x1f222b);
                let Some(picture) = formula_picture(formula, size, ink) else {
                    return run(&span.content, "");
                };
                self.picture(&picture, &span.content, formula.descent * size)
            }
        }
    }

    /// A picture within a line, `drop` pixels below the baseline.
    fn picture(&mut self, picture: &Picture, text: &str, drop: f32) -> String {
        let Some(path) = self.package.picture("word", &picture.data) else {
            return run("[image]", "");
        };
        let id = self.rels.add("image", &path);
        self.pictures += 1;
        let number = self.pictures;
        let scale = (PAGE.0 / picture.width)
            .min(PAGE.1 / picture.height)
            .min(1.);
        let (width, height) = (emu(picture.width * scale), emu(picture.height * scale));
        let text = xml_escape(&one_line(text));
        let position = if drop > 0. {
            // Half points; a pixel is 0.75 points.
            format!("<w:rPr><w:position w:val=\"-{:.0}\"/></w:rPr>", drop * 1.5)
        } else {
            String::new()
        };
        format!(
            "<w:r>{position}<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{width}\" cy=\"{height}\"/><wp:docPr id=\"{number}\" name=\"Picture {number}\" descr=\"{text}\"/>\
             <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic>\
             <pic:nvPicPr><pic:cNvPr id=\"{number}\" name=\"Picture {number}\"/><pic:cNvPicPr/></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{width}\" cy=\"{height}\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>\
             </wp:inline></w:drawing></w:r>"
        )
    }
}

fn list_item(list: usize, level: usize) -> String {
    format!(
        "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{list}\"/></w:numPr>",
        level.min(8)
    )
}

fn properties(style: note::Style, span: &Span) -> String {
    let mut out = String::new();
    // The order is part of the format.
    let parts = [
        (span.link.is_some(), "<w:rStyle w:val=\"Hyperlink\"/>"),
        (
            style.code,
            "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/>",
        ),
        (style.bold, "<w:b/>"),
        (style.italic, "<w:i/>"),
        (style.strike, "<w:strike/>"),
    ];
    for (on, xml) in parts {
        if on {
            out += xml;
        }
    }
    out
}

fn run(text: &str, properties: &str) -> String {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(line)))
        .collect();
    let text = lines.join("<w:br/>");
    format!("<w:r><w:rPr>{properties}</w:rPr>{text}</w:r>")
}

fn styles(sheet: &Sheet) -> String {
    let theme = sheet.look();
    let white = Color::hex(0xffffff);
    // Bright colours of dark themes would be hard to read on paper.
    let ink = |color: Color| {
        let mut color = color;
        while color.luminance() > 0.25 {
            color = color.mix(Color::hex(0), 0.2);
        }
        rgb(color)
    };
    let (root, main) = (ink(theme.root), ink(theme.branches[0]));
    let shade = rgb(white.mix(theme.branches[0], 0.12));
    let heading = |level: usize, size: usize, color: &str| {
        format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"Heading{level}\"><w:name w:val=\"heading {level}\"/>\
             <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
             <w:pPr><w:keepNext/><w:spacing w:before=\"280\" w:after=\"80\"/><w:outlineLvl w:val=\"{}\"/></w:pPr>\
             <w:rPr><w:b/><w:color w:val=\"{color}\"/><w:sz w:val=\"{size}\"/></w:rPr></w:style>",
            level - 1
        )
    };
    format!(
        "<w:styles {SPACES}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/>\
         <w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"80\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Title\"><w:name w:val=\"Title\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:spacing w:after=\"200\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"{root}\"/><w:sz w:val=\"56\"/></w:rPr></w:style>\
         {}{}{}\
         <w:style w:type=\"paragraph\" w:styleId=\"Callout\"><w:name w:val=\"Callout\"/><w:basedOn w:val=\"Normal\"/>\
         <w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{shade}\"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>\
         <w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr></w:style></w:styles>",
        heading(1, 36, &main),
        heading(2, 30, &main),
        heading(3, 26, &main),
    )
}

fn numbering() -> String {
    let levels: String = (0..9)
        .map(|level| {
            let bullet = ["•", "◦", "▪"][level % 3];
            let left = (level + 1) * 360;
            format!(
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"{bullet}\"/>\
                 <w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" w:hanging=\"260\"/></w:pPr></w:lvl>"
            )
        })
        .collect();
    format!(
        "<w:numbering {SPACES}><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{levels}</w:abstractNum>\
         <w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"
    )
}
