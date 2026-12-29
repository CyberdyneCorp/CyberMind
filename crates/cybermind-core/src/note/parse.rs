use crate::import::{indentation, numbered};
use crate::math::{self, Piece};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

/// A stretch of text that looks the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// For a formula its LaTeX with the dollar signs.
    pub content: String,
    pub style: Style,
    pub link: Option<String>,
    pub math: bool,
}

impl Span {
    pub fn text(&self) -> &str {
        &self.content
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paragraph,
    /// 1 to 6.
    Heading(u8),
    /// Depth of the list, from 0.
    Bullet(usize),
    /// Depth of the list, and the number of the item.
    Number(usize, u32),
    Quote,
    Code,
}

/// One line of a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub spans: Vec<Span>,
}

pub fn parse(note: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut in_code = false;
    for line in note.trim_end().lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        blocks.push(if in_code {
            let mut span = Span {
                content: line.to_owned(),
                ..Default::default()
            };
            span.style.code = true;
            Block {
                kind: Kind::Code,
                spans: vec![span],
            }
        } else {
            let (kind, text) = kind(line);
            Block {
                kind,
                spans: spans(text),
            }
        });
    }
    blocks
}

fn kind(line: &str) -> (Kind, &str) {
    let text = line.trim();
    let depth = (indentation(line) / 2).min(8);
    let level = text.bytes().take_while(|b| *b == b'#').count();
    if let (1..=6, Some(rest)) = (level, text[level..].strip_prefix(' ')) {
        return (Kind::Heading(level as u8), rest.trim());
    }
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|b| text.strip_prefix(b)) {
        return (Kind::Bullet(depth), rest.trim());
    }
    if let Some((number, rest)) = numbered(text) {
        return (Kind::Number(depth, number), rest.trim());
    }
    if let Some(rest) = text.strip_prefix('>') {
        return (Kind::Quote, rest.trim());
    }
    (Kind::Paragraph, text)
}

/// Reads the formatting within a line.
fn spans(text: &str) -> Vec<Span> {
    let mut reader = Reader::default();
    let pieces = math::pieces(text);
    let mut at = 0;
    for piece in pieces {
        match piece {
            Piece::Text(words) => {
                reader.words(words, &text[at + words.len()..]);
                at += words.len();
            }
            Piece::Math(math) => {
                reader.finish();
                reader.push(math.source.to_owned(), None, true);
                at += math.source.len();
            }
        }
    }
    reader.finish();
    reader.spans
}

#[derive(Default)]
struct Reader {
    spans: Vec<Span>,
    style: Style,
    text: String,
}

impl Reader {
    fn push(&mut self, content: String, link: Option<String>, math: bool) {
        self.spans.push(Span {
            content,
            style: self.style,
            link,
            math,
        });
    }

    fn finish(&mut self) {
        let text = std::mem::take(&mut self.text);
        if !text.is_empty() {
            self.push(text, None, false);
        }
    }

    /// `after` is the rest of the line, where formatting may end.
    fn words(&mut self, words: &str, after: &str) {
        let mut rest = words;
        while let Some(c) = rest.chars().next() {
            rest = match c {
                '\\' => self.escaped(rest),
                '*' | '_' | '~' => self.emphasis(rest, after),
                '`' => self.code(rest),
                '[' => self.link(rest),
                _ => self.literal(rest, c.len_utf8()),
            };
        }
    }

    fn literal<'a>(&mut self, rest: &'a str, length: usize) -> &'a str {
        self.text.push_str(&rest[..length]);
        &rest[length..]
    }

    fn escaped<'a>(&mut self, rest: &'a str) -> &'a str {
        match rest[1..].chars().next() {
            Some(c) if c.is_ascii_punctuation() => self.literal(&rest[1..], 1),
            _ => self.literal(rest, 1),
        }
    }

    fn emphasis<'a>(&mut self, rest: &'a str, after: &str) -> &'a str {
        let marks = ["**", "__", "~~", "*", "_"];
        let Some(mark) = marks.into_iter().find(|mark| rest.starts_with(mark)) else {
            return self.literal(rest, 1);
        };
        let next = &rest[mark.len()..];
        let on = self.is_on(mark);
        let before = self.text.chars().next_back();
        let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let works = if on {
            !before.is_some_and(char::is_whitespace)
                && (!mark.starts_with('_') || !in_word(next.chars().next()))
        } else {
            let first = next.chars().next().or(after.chars().next());
            first.is_some_and(|c| !c.is_whitespace())
                && (!mark.starts_with('_') || !in_word(before))
                && (next.contains(mark) || after.contains(mark))
        };
        if !works {
            return self.literal(rest, mark.len());
        }
        self.finish();
        let style = &mut self.style;
        match mark {
            "**" | "__" => style.bold = !on,
            "~~" => style.strike = !on,
            _ => style.italic = !on,
        }
        next
    }

    fn is_on(&self, mark: &str) -> bool {
        match mark {
            "**" | "__" => self.style.bold,
            "~~" => self.style.strike,
            _ => self.style.italic,
        }
    }

    fn code<'a>(&mut self, rest: &'a str) -> &'a str {
        let Some(end) = rest[1..].find('`').filter(|end| *end > 0) else {
            return self.literal(rest, 1);
        };
        self.finish();
        self.style.code = true;
        self.push(rest[1..=end].to_owned(), None, false);
        self.style.code = false;
        &rest[end + 2..]
    }

    fn link<'a>(&mut self, rest: &'a str) -> &'a str {
        let parts = rest[1..].split_once("](").and_then(|(label, more)| {
            let (target, next) = more.split_once(')')?;
            (!label.is_empty() && !label.contains('[')).then_some((label, target, next))
        });
        let Some((label, target, next)) = parts else {
            return self.literal(rest, 1);
        };
        self.finish();
        // Formatting inside the label, such as `[**now**](…)`.
        let mut inner = Reader {
            style: self.style,
            ..Default::default()
        };
        inner.words(label, "");
        inner.finish();
        for mut span in inner.spans {
            span.link = Some(target.trim().to_owned());
            self.spans.push(span);
        }
        next
    }
}

/// Text that Markdown shows exactly as it is.
pub fn escape(text: &str) -> String {
    let lines = text.split('\n').map(escape_line);
    lines.collect::<Vec<_>>().join("\n")
}

fn escape_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let start = line.trim_start();
    if kind(start).0 != Kind::Paragraph {
        let digits = start.bytes().take_while(u8::is_ascii_digit).count();
        out.push_str(&start[..digits]);
        out.push('\\');
        out.push_str(&escape_words(&start[digits..]));
        return out;
    }
    for piece in math::pieces(line) {
        match piece {
            Piece::Text(text) => out.push_str(&escape_words(text)),
            Piece::Math(math) => out.push_str(math.source),
        }
    }
    out
}

fn escape_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, c) in text.char_indices() {
        // `\$` stays: it is a dollar sign here and in titles.
        let special = matches!(c, '`' | '*' | '_' | '[' | '~')
            || (c == '\\' && !text[index + 1..].starts_with('$'));
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
