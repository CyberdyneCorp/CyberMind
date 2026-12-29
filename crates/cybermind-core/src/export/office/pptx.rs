use std::fmt::Write;

use anyhow::Result;

use super::{Package, Rels, emu, rgb};
use crate::color::Color;
use crate::date;
use crate::export::{below, one_line, png, render, roots, web_link, xml_escape};
use crate::math::{self, Piece};
use crate::model::{Content, Sheet, TopicId};
use crate::note;
use crate::picture::Picture;
use crate::theme::Theme;

/// Slide size in pixels, 13.33 by 7.5 inches.
const SLIDE: (f32, f32) = (1280., 720.);
const MARGIN: f32 = 72.;
/// Lines of text that fit on a slide.
const LINES: usize = 11;

const SPACES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
    xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
    xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const KIND: &str = "officedocument.presentationml";
const NO_GROUP: &str =
    "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";

/// A slide with the whole map, then one for every topic that has subtopics.
/// Notes become speaker notes.
pub fn pptx(sheet: &Sheet, root: TopicId) -> Result<Vec<u8>> {
    let focus = Some(root).filter(|root| *root != sheet.root);
    let mut deck = Deck {
        sheet,
        theme: sheet.look(),
        package: Package::default(),
        slides: 0,
    };
    let scene = render(sheet, focus);
    let size = scene.bounds();
    let map = Picture {
        data: png(&scene, 2.)?.into(),
        width: size.w + 80.,
        height: size.h + 80.,
        source: String::new(),
    };
    deck.map_slide(root, &map);
    for id in roots(sheet, root) {
        for id in sheet.subtree(id) {
            let topic = sheet.content(id);
            let shown = topic.image.is_some() || !topic.note.is_empty();
            // The shapes of a diagram are on its picture already.
            let has_list = !below(sheet, id).is_empty() && !sheet.is_diagram();
            if has_list || (shown && id != root) {
                deck.topic_slides(id);
            }
        }
    }
    let title = one_line(sheet.content(root).caption());
    deck.finish(&title)
}

struct Deck<'a> {
    sheet: &'a Sheet,
    theme: &'a Theme,
    package: Package,
    slides: usize,
}

/// One line of a list.
struct Item {
    level: usize,
    text: String,
    link: Option<String>,
    strike: bool,
}

/// Where something goes, in pixels.
#[derive(Clone, Copy)]
struct Area(f32, f32, f32, f32);

impl Area {
    fn xml(self) -> String {
        format!(
            "<a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>",
            emu(self.0),
            emu(self.1),
            emu(self.2),
            emu(self.3)
        )
    }

    /// The picture as large as possible, but not enlarged much.
    fn fitted(self, picture: &Picture) -> Area {
        let scale = (self.2 / picture.width)
            .min(self.3 / picture.height)
            .min(2.);
        let (w, h) = (picture.width * scale, picture.height * scale);
        Area(self.0 + (self.2 - w) / 2., self.1 + (self.3 - h) / 2., w, h)
    }
}

impl Deck<'_> {
    fn map_slide(&mut self, root: TopicId, map: &Picture) {
        let mut rels = Rels::default();
        let area = Area(24., 24., SLIDE.0 - 48., SLIDE.1 - 48.).fitted(map);
        let content = self.sheet.content(root);
        let picture = self.picture(map, area, content.caption(), 3, &mut rels);
        // Outside the slide, so that outlines and screen readers have a title.
        let title = Area(MARGIN, -80., SLIDE.0 - MARGIN * 2., 60.);
        let title = self.title(content, "", title);
        self.slide(&(title + &picture), &content.note, rels);
    }

    /// More than one if the subtopics do not fit.
    fn topic_slides(&mut self, id: TopicId) {
        let content = self.sheet.content(id);
        let items = self.items(id);
        let pages: Vec<&[Item]> = if items.is_empty() {
            vec![&[]]
        } else {
            items.chunks(LINES).collect()
        };
        let count = pages.len();
        for (index, page) in pages.into_iter().enumerate() {
            let mut rels = Rels::default();
            let number = if count > 1 {
                format!(" ({}/{count})", index + 1)
            } else {
                String::new()
            };
            let title = Area(MARGIN, 44., SLIDE.0 - MARGIN * 2., 90.);
            let mut shapes = self.title(content, &number, title);
            let mut area = Area(MARGIN, 156., SLIDE.0 - MARGIN * 2., SLIDE.1 - 216.);
            if let Some(image) = content.image.as_ref().filter(|_| index == 0) {
                let half = if page.is_empty() {
                    area.2
                } else {
                    area.2 * 0.42
                };
                let space = Area(area.0 + area.2 - half, area.1, half, area.3);
                let caption = content.caption();
                shapes += &self.picture(image, space.fitted(image), caption, 9, &mut rels);
                area.2 -= half + 24.;
            }
            if !page.is_empty() {
                shapes += &self.list(page, area, &mut rels);
            }
            let note = if index == 0 {
                content.note.as_str()
            } else {
                ""
            };
            self.slide(&shapes, note, rels);
        }
    }

    /// Subtopics and theirs. Deeper ones are on slides of their own.
    fn items(&self, id: TopicId) -> Vec<Item> {
        let mut items = Vec::new();
        for child in below(self.sheet, id) {
            items.push(self.item(child, 0));
            let deeper = below(self.sheet, child).into_iter();
            items.extend(deeper.map(|id| self.item(id, 1)));
        }
        items
    }

    fn item(&self, id: TopicId, level: usize) -> Item {
        let content = self.sheet.content(id);
        let mut text = match content.markers.task {
            Some(true) => "☑ ".to_owned(),
            Some(false) => "☐ ".to_owned(),
            None => String::new(),
        };
        text += &words(content.caption());
        let dates = date::range_text(content.start, content.due);
        let people = content.people().map(str::to_owned);
        for fact in dates.into_iter().chain(people) {
            let _ = write!(text, "  · {fact}");
        }
        Item {
            level,
            text,
            link: web_link(content.address()).map(str::to_owned),
            strike: content.markers.task == Some(true) || content.style.strike,
        }
    }

    fn title(&self, content: &Content, more: &str, area: Area) -> String {
        let color = rgb(readable(self.theme.root, self.theme));
        let text = xml_escape(&(words(content.caption()) + more));
        format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
             <p:spPr><a:xfrm>{}</a:xfrm></p:spPr><p:txBody><a:bodyPr anchor=\"b\"><a:normAutofit/></a:bodyPr><a:lstStyle/>\
             <a:p><a:r><a:rPr lang=\"en-US\" sz=\"3600\" b=\"1\"><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill></a:rPr><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>",
            area.xml()
        )
    }

    fn list(&self, items: &[Item], area: Area, rels: &mut Rels) -> String {
        let text = rgb(self.theme.text);
        let accent = rgb(readable(self.theme.branches[0], self.theme));
        let mut paragraphs = String::new();
        for item in items {
            let (size, left) = if item.level == 0 {
                (2200, 285_750)
            } else {
                (1800, 685_800)
            };
            let strike = if item.strike {
                " strike=\"sngStrike\""
            } else {
                ""
            };
            let link = item.link.as_ref().map(|link| {
                let id = rels.web(link);
                format!("<a:hlinkClick r:id=\"{id}\"/>")
            });
            let _ = write!(
                paragraphs,
                "<a:p><a:pPr marL=\"{left}\" indent=\"-285750\" lvl=\"{}\"><a:spcBef><a:spcPts val=\"700\"/></a:spcBef>\
                 <a:buClr><a:srgbClr val=\"{accent}\"/></a:buClr><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/></a:pPr>\
                 <a:r><a:rPr lang=\"en-US\" sz=\"{size}\"{strike}><a:solidFill><a:srgbClr val=\"{text}\"/></a:solidFill>{}</a:rPr><a:t>{}</a:t></a:r></a:p>",
                item.level,
                link.unwrap_or_default(),
                xml_escape(&item.text)
            );
        }
        format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"4\" name=\"Content\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr>\
             <p:spPr><a:xfrm>{}</a:xfrm></p:spPr><p:txBody><a:bodyPr><a:normAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>",
            area.xml()
        )
    }

    fn picture(
        &mut self,
        picture: &Picture,
        area: Area,
        text: &str,
        id: usize,
        rels: &mut Rels,
    ) -> String {
        let Some(path) = self.package.picture("ppt", &picture.data) else {
            return String::new();
        };
        let link = rels.add("image", &format!("../{path}"));
        format!(
            "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture {id}\" descr=\"{}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>\
             <p:blipFill><a:blip r:embed=\"{link}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
             <p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
            xml_escape(&one_line(text)),
            area.xml()
        )
    }

    fn slide(&mut self, shapes: &str, speech: &str, mut rels: Rels) {
        self.slides += 1;
        let number = self.slides;
        rels.add("slideLayout", "../slideLayouts/slideLayout1.xml");
        if !speech.is_empty() {
            rels.add(
                "notesSlide",
                &format!("../notesSlides/notesSlide{number}.xml"),
            );
            self.notes_slide(number, speech);
        }
        let path = format!("ppt/slides/slide{number}.xml");
        let xml = format!(
            "<p:sld {SPACES}><p:cSld><p:spTree>{NO_GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
        );
        self.package.part(&path, &format!("{KIND}.slide"), xml);
        let path = format!("ppt/slides/_rels/slide{number}.xml.rels");
        self.package.rels(&path, &rels);
    }

    fn notes_slide(&mut self, number: usize, speech: &str) {
        let speech = note::plain(speech);
        let lines = speech.lines().map(|line| {
            let line = xml_escape(line);
            format!("<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{line}</a:t></a:r></a:p>")
        });
        let xml = format!(
            "<p:notes {SPACES}><p:cSld><p:spTree>{NO_GROUP}\
             <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>\
             <p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/>\
             <p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
            lines.collect::<String>()
        );
        let path = format!("ppt/notesSlides/notesSlide{number}.xml");
        self.package.part(&path, &format!("{KIND}.notesSlide"), xml);
        let mut rels = Rels::default();
        rels.add("notesMaster", "../notesMasters/notesMaster1.xml");
        rels.add("slide", &format!("../slides/slide{number}.xml"));
        let path = format!("ppt/notesSlides/_rels/notesSlide{number}.xml.rels");
        self.package.rels(&path, &rels);
    }

    fn finish(mut self, title: &str) -> Result<Vec<u8>> {
        let mut rels = Rels::default();
        let master = rels.add("slideMaster", "slideMasters/slideMaster1.xml");
        let notes = rels.add("notesMaster", "notesMasters/notesMaster1.xml");
        let mut slides = String::new();
        for number in 1..=self.slides {
            let id = rels.add("slide", &format!("slides/slide{number}.xml"));
            let _ = write!(slides, "<p:sldId id=\"{}\" r:id=\"{id}\"/>", 255 + number);
        }
        let xml = format!(
            "<p:presentation {SPACES}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"{master}\"/></p:sldMasterIdLst>\
             <p:notesMasterIdLst><p:notesMasterId r:id=\"{notes}\"/></p:notesMasterIdLst><p:sldIdLst>{slides}</p:sldIdLst>\
             <p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
            emu(SLIDE.0),
            emu(SLIDE.1)
        );
        self.masters();
        let package = &mut self.package;
        package.part(
            "ppt/presentation.xml",
            &format!("{KIND}.presentation.main"),
            xml,
        );
        package.rels("ppt/_rels/presentation.xml.rels", &rels);
        package.rels("_rels/.rels", &Rels::root("ppt/presentation.xml"));
        self.package.finish(title)
    }

    /// Slide master, its layout, and the master of the speaker notes.
    fn masters(&mut self) {
        let background = rgb(self.theme.background);
        let map = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" \
                   accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";
        let holder = |id: usize, kind: &str, area: Area| {
            format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{kind}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"{kind}\"{}/></p:nvPr></p:nvSpPr>\
                 <p:spPr><a:xfrm>{}</a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>\
                 <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody></p:sp>",
                if kind == "body" { " idx=\"1\"" } else { "" },
                area.xml()
            )
        };
        let shapes = holder(2, "title", Area(MARGIN, 44., SLIDE.0 - MARGIN * 2., 90.))
            + &holder(
                3,
                "body",
                Area(MARGIN, 156., SLIDE.0 - MARGIN * 2., SLIDE.1 - 216.),
            );
        let mut rels = Rels::default();
        let layout = rels.add("slideLayout", "../slideLayouts/slideLayout1.xml");
        rels.add("theme", "../theme/theme1.xml");
        let package = &mut self.package;
        package.part(
            "ppt/slideMasters/slideMaster1.xml",
            &format!("{KIND}.slideMaster"),
            format!(
                "<p:sldMaster {SPACES}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{background}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>\
                 <p:spTree>{NO_GROUP}{shapes}</p:spTree></p:cSld>{map}<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"{layout}\"/></p:sldLayoutIdLst>\
                 <p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"
            ),
        );
        package.rels("ppt/slideMasters/_rels/slideMaster1.xml.rels", &rels);
        package.part(
            "ppt/slideLayouts/slideLayout1.xml",
            &format!("{KIND}.slideLayout"),
            format!(
                "<p:sldLayout {SPACES} type=\"obj\"><p:cSld name=\"Title and Content\"><p:spTree>{NO_GROUP}{shapes}</p:spTree></p:cSld>\
                 <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"
            ),
        );
        let mut rels = Rels::default();
        rels.add("slideMaster", "../slideMasters/slideMaster1.xml");
        package.rels("ppt/slideLayouts/_rels/slideLayout1.xml.rels", &rels);

        let notes = holder(2, "body", Area(72., 456., 576., 432.));
        package.part(
            "ppt/notesMasters/notesMaster1.xml",
            &format!("{KIND}.notesMaster"),
            format!("<p:notesMaster {SPACES}><p:cSld><p:spTree>{NO_GROUP}{notes}</p:spTree></p:cSld>{map}</p:notesMaster>"),
        );
        let mut rels = Rels::default();
        rels.add("theme", "../theme/theme2.xml");
        package.rels("ppt/notesMasters/_rels/notesMaster1.xml.rels", &rels);
        for number in 1..=2 {
            let path = format!("ppt/theme/theme{number}.xml");
            package.part(&path, "officedocument.theme", office_theme(self.theme));
        }
    }
}

/// The title on one line. Slides show formulas as LaTeX; the map on the first
/// slide has them typeset.
fn words(title: &str) -> String {
    let piece = |piece| match piece {
        Piece::Text(text) => math::plain(text),
        Piece::Math(math) => math.source.to_owned(),
    };
    let text: String = math::pieces(title).into_iter().map(piece).collect();
    one_line(&text)
}

/// The colour, or the text colour if it would be lost on the background.
fn readable(color: Color, theme: &Theme) -> Color {
    let (a, b) = (color.luminance(), theme.background.luminance());
    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    if contrast >= 3. { color } else { theme.text }
}

fn office_theme(theme: &Theme) -> String {
    let color = |name: &str, color: Color| {
        format!("<a:{name}><a:srgbClr val=\"{}\"/></a:{name}>", rgb(color))
    };
    let branches = theme.branches.iter().cycle().take(6).enumerate();
    let accents = branches.map(|(n, branch)| color(&format!("accent{}", n + 1), *branch));
    let accents: String = accents.collect();
    let font = "<a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>";
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = format!("<a:ln w=\"9525\">{fill}</a:ln>");
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        "<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{}\"><a:themeElements><a:clrScheme name=\"Map\">\
         {}{}{}{}{accents}{}{}</a:clrScheme>\
         <a:fontScheme name=\"Map\"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme>\
         <a:fmtScheme name=\"Map\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{line}{line}{line}</a:lnStyleLst>\
         <a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme>\
         </a:themeElements></a:theme>",
        xml_escape(&theme.name),
        color("dk1", theme.text),
        color("lt1", theme.background),
        color("dk2", theme.root),
        color("lt2", theme.background.mix(theme.text, 0.1)),
        color("hlink", readable(theme.branches[0], theme)),
        color("folHlink", readable(theme.branches[0], theme)),
    )
}
