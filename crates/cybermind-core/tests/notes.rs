use cybermind_core::note::{self, Kind};

fn html(note: &str) -> String {
    note::to_html(note, |formula| format!("[{formula}]"))
}

#[test]
fn formatting_becomes_html() {
    for (markdown, expected) in [
        (
            "a **b *c* d**",
            "<p>a <strong>b </strong><strong><em>c</em></strong><strong> d</strong></p>",
        ),
        ("~~no~~ `a*b`", "<p><s>no</s> <code>a*b</code></p>"),
        ("2 * 3 * 4 a_b_c", "<p>2 * 3 * 4 a_b_c</p>"),
        (r"\*x\* $a*b*c$", "<p>*x* [$a*b*c$]</p>"),
        (
            "**a $x$ b**",
            "<p><strong>a </strong><strong>[$x$]</strong><strong> b</strong></p>",
        ),
        (
            "[x](https://a.b)",
            "<p><a href=\"https://a.b\" rel=\"noopener\">x</a></p>",
        ),
        ("[x](javascript:alert)", "<p>x</p>"),
        ("<b>&", "<p>&lt;b&gt;&amp;</p>"),
        (
            "- a\n  - b\n- c",
            "<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul>",
        ),
        ("- a\n1. b", "<ul><li>a</li></ul><ol><li>b</li></ol>"),
        ("```\n- x\n```", "<pre><code>- x</code></pre>"),
        ("**open", "<p>**open</p>"),
    ] {
        assert_eq!(html(markdown), expected, "{markdown}");
    }
}

#[test]
fn notes_survive_html_and_back() {
    for markdown in [
        "**bold** and *slanted*, ~~gone~~",
        "# Title\n## Sub\ntext",
        "- a\n  - b\n    1. c\n    2. d\n- e",
        "> quote\n\nafter an empty line",
        "a [link](https://a.b/c) here",
        "$E = mc^2$ and $$\\frac{a_1}{b_1}$$",
        r"\- no list, 5 \* 3 \_x\_ \[y](z) \~",
        r"1\. no list",
        "a & b < c",
    ] {
        assert_eq!(
            note::from_html(&note::to_html(markdown, |f| f.replace('&', "&amp;"))),
            markdown
        );
    }
}

#[test]
fn reads_html_as_other_programs_write_it() {
    for (html, markdown) in [
        ("<div><strong>bold </strong>note</div>", "**bold** note"),
        ("<p>a<br>b</p>\n<p>c&nbsp;d</p>", "a\nb\nc d"),
        ("<b>two<br>lines</b>", "**two**\n**lines**"),
        (
            "<html><head><style>p{}</style></head><body>x</body></html>",
            "x",
        ),
        ("<ul>\n <li><p>a</p></li>\n</ul>", "- a"),
        ("<b></b><i> </i>x", "x"),
        // Damaged.
        ("</b></ul></a>a<b", "a"),
        ("<a href=>x</a>&bad;&#99999999;", "x&bad;&#99999999;"),
        ("é<b>é</b>&", "é**é**&"),
    ] {
        assert_eq!(note::from_html(html), markdown, "{html}");
    }
}

#[test]
fn plain_text_and_layout() {
    assert_eq!(note::plain("# A\n- **b**\n1. [c](d)"), "A\n• b\n1. c");
    assert_eq!(note::parse("  - x")[0].kind, Kind::Bullet(1));
    assert!(note::problem(r"$\nope$").is_some());
    assert!(note::problem("costs $5").is_none());
    let black = cybermind_core::Color::hex(0);
    let colors = note::Colors {
        text: black,
        link: black,
    };
    let long = "word ".repeat(60) + "$\\frac{a}{b}$\n- item `code`\n> quote";
    let (items, height) = note::layout(&long, 200., 13., colors);
    assert!(height > 100.);
    assert!(
        items
            .iter()
            .all(|item| item.bounds().right() < 215. && item.bounds().bottom() < height + 5.)
    );
}
