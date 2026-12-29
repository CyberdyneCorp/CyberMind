//! Formulas in titles: finding, drawing, exporting and exchanging them.

use cybermind_core::export::{Format, export, html, markdown, mermaid_flowchart, svg};
use cybermind_core::math::{Formula, Math, Piece, pieces, problem};
use cybermind_core::xmind::Report;
use cybermind_core::{Document, Layout, Scene, Sheet, Theme, TopicTree, import};

fn formulas(title: &str) -> Vec<&str> {
    let pieces = pieces(title).into_iter();
    let latex = pieces.filter_map(|piece| match piece {
        Piece::Math(math) => Some(math.latex),
        Piece::Text(_) => None,
    });
    latex.collect()
}

fn formula(latex: &str) -> anyhow::Result<Formula> {
    Formula::new(Math {
        latex,
        display: true,
        source: "",
    })
}

fn document(titles: &[&str]) -> Document {
    let topics = titles.iter().map(|title| TopicTree::new(*title));
    Document::from_sheet(Sheet::from_tree("S", TopicTree::new("Root").with(topics)))
}

fn titles(document: &Document) -> Vec<&str> {
    let sheet = &document.sheets[0];
    let children = &sheet.topic(sheet.root).children;
    let titles = children.iter().map(|id| sheet.content(*id).title.as_str());
    titles.collect()
}

fn drawing(title: &str) -> String {
    let sheet = &document(&[title]).sheets[0];
    let theme = Theme::by_id(&sheet.theme);
    let layout = Layout::compute(sheet, theme, None);
    svg(&Scene::build(sheet, theme, &layout))
}

#[test]
fn formulas_are_told_from_prices() {
    assert_eq!(
        formulas("Energy $E=mc^2$ and $$a\\$b$$"),
        ["E=mc^2", "a\\$b"]
    );
    assert_eq!(formulas("the $n$th, ($x$), $y$."), ["n", "x", "y"]);
    for text in [
        "$5 to $10",
        "$5-$10",
        "5$ or 6$",
        "US$1,$2",
        "$HOME/$USER",
        "\\$x$",
        "$$",
        "$$$$",
        "$ x $",
        "$",
        "a\\",
        "$é",
        "",
    ] {
        assert_eq!(formulas(text), [""; 0], "{text}");
        let whole: Vec<_> = if text.is_empty() {
            vec![]
        } else {
            vec![Piece::Text(text)]
        };
        assert_eq!(pieces(text), whole);
    }
}

#[test]
fn common_latex_is_typeset() {
    for latex in [
        r"\frac{-b \pm \sqrt{b^2-4ac}}{2a}",
        r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
        r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
        r"\begin{cases} 1 & x > 0 \\ 0 & \text{otherwise} \end{cases}",
        r"\begin{aligned} a &= b \\ &= c \end{aligned}",
        r"\left( \sum_{i=1}^{n} \vec{x}_i \right) \in \mathbb{R}^n",
        r"\ce{2H2 + O2 -> 2H2O}",
        r"\color{red}{x} \neq \mathcal{L} \xrightarrow{f} \overbrace{a+b}^{n}",
        r"\boxed{x} \cancel{y} \begin{array}{c:c} a & b \\ \hdashline c & d \end{array}",
    ] {
        let formula = formula(latex).unwrap_or_else(|error| panic!("{latex}: {error}"));
        assert!(formula.width > 1. && !formula.shapes.is_empty(), "{latex}");
    }
}

#[test]
fn bad_formulas_are_errors() {
    let nested = format!("{}x{}", "{".repeat(1500), "}".repeat(1500));
    let bomb = r"\def\a{xxxxxxxxxx}\def\b{\a\a\a\a\a\a\a\a\a\a}\def\c{\b\b\b\b\b\b\b\b\b\b}\def\d{\c\c\c\c\c\c\c\c\c\c}\d\d\d\d\d\d\d\d\d\d\d\d\d\d\d\d\d\d\d\d";
    let long = "x".repeat(5000);
    for latex in [
        r"\frac{a}",
        r"\nonsense",
        r"\def\a{\a}\a",
        r"\rule{99999em}{1em}",
        r"\text{中}",
        &nested,
        bomb,
        &long,
    ] {
        assert!(formula(latex).is_err(), "{}", &latex[..latex.len().min(40)]);
    }
    assert!(problem("ok $x$, bad $\\frac{a}$").is_some());
    assert_eq!(problem("ok $x$ for $5"), None);
}

#[test]
fn formulas_are_drawn_and_broken_ones_shown_as_typed() {
    let good = drawing("Energy $E=mc^2$ now");
    assert!(good.contains(">Energy </text>") && good.contains("> now</text>"));
    assert!(!good.contains("mc^2"));
    assert!(drawing("Broken $\\frac{a}$").contains("Broken $\\frac{a}$</text>"));
    assert!(drawing("costs \\$5").contains("costs $5</text>"));
}

#[test]
fn formulas_make_room_for_themselves() {
    let size = |title: &str| {
        let sheet = &document(&[title]).sheets[0];
        let layout = Layout::compute(sheet, Theme::by_id(&sheet.theme), None);
        let id = sheet.topic(sheet.root).children[0];
        let rect = layout.nodes[&id].rect;
        (rect.w, rect.h)
    };
    assert_eq!(size("plain\ntext").1, size("other\ntext").1);
    assert!(size(r"$$\sum_{i=1}^{n} \frac{a}{b}$$").1 > size("text").1 * 1.5);
    let words = "word ".repeat(30);
    let (wide, high) = size(&format!("{words} $x+y$ {words}"));
    assert!(wide < 420. && high > 80., "{wide} {high}");
}

#[test]
fn markdown_keeps_latex() {
    let all = [
        r"Mean $\bar{x}_1 * y_2$ of *all*",
        r"$$\frac{a_1}{b^{**}}$$",
        r"\$x$ costs $5",
    ];
    let document = document(&all);
    let sheet = &document.sheets[0];
    let text = markdown(sheet, sheet.root);
    assert!(
        text.contains(r"Mean $\bar{x}_1 * y_2$ of \*all\*"),
        "{text}"
    );
    let back = import::open("a.md", text.as_bytes()).unwrap();
    assert_eq!(titles(&back), all);
    let bold = import::open("a.md", b"# R\n- so **$a**b$** it").unwrap();
    assert_eq!(titles(&bold), ["so $a**b$ it"]);
}

#[test]
fn other_formats_show_formulas() {
    let document = document(&[r"If $a<b$ & c", r"$\frac{a}$"]);
    let sheet = &document.sheets[0];
    let page = html(sheet, sheet.root);
    assert!(page.contains("If <svg ") && page.contains("aria-label=\"a&lt;b\""));
    assert!(page.contains("</svg> &amp; c") && page.contains(r"$\frac{a}$"));
    let chart = mermaid_flowchart(sheet, sheet.root);
    assert!(chart.contains(r#""If $$a\lt b$$ & c""#), "{chart}");
    for format in [Format::Png, Format::Pdf] {
        assert!(!export(&document, 0, None, format).unwrap().is_empty());
    }
}

fn through_xmind(document: &Document) -> (Document, Report) {
    let bytes = export(document, 0, None, Format::XMind).unwrap();
    import::open_with_report("a.xmind", &bytes).unwrap()
}

#[test]
fn xmind_equations_survive() {
    let all = [
        r"$$\frac{a}{b}$$",
        "$$x^2$$\nParabola",
        "inline $x$ only",
        "plain",
    ];
    let (mut back, report) = through_xmind(&document(&all));
    assert_eq!(titles(&back), all);
    assert!(report.is_empty(), "{report:?}");
    let first = back.sheets[0].topic(back.sheets[0].root).children[0];
    let original = |document: &Document| document.sheets[0].content(first).original.clone();
    let before = original(&back).unwrap();
    assert_eq!(before.json["title"], "");
    assert_eq!(before.json["image"]["isMathJaxImage"], true);
    let equation = &before.json["extensions"][0];
    assert_eq!(equation["provider"], "org.xmind.ui.mathJax");
    assert_eq!(equation["content"]["content"], r"\frac{a}{b}");
    assert_eq!(before.files.len(), 1, "with its picture");

    assert_eq!(original(&through_xmind(&back).0), original(&back));

    back.sheets[0].edit(first, |content| content.title = "Text".into());
    let (changed, _) = through_xmind(&back);
    let after = original(&changed).unwrap();
    assert_eq!(titles(&changed)[0], "Text");
    assert!(!after.json.contains_key("image") && !after.json.contains_key("extensions"));
}

#[test]
fn an_image_displaces_an_xmind_equation() {
    let (mut document, _) = through_xmind(&document(&["$$x^2$$"]));
    let mut png = std::io::Cursor::new(Vec::new());
    let pixels = image::RgbaImage::new(40, 40);
    pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let picture = cybermind_core::Picture::new(png.into_inner()).unwrap();
    let id = document.sheets[0].topic(document.sheets[0].root).children[0];
    document.sheets[0].edit(id, |content| content.image = Some(picture));
    let (back, _) = through_xmind(&document);
    let content = back.sheets[0].content(id);
    assert_eq!(content.title, "$$x^2$$");
    assert!(content.image.is_some());
}
