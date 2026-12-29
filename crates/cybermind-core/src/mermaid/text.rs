//! Titles in Mermaid's notation.

use crate::math::{self, Piece};

/// Reads the text of a node or line: quotes, line breaks, codes and formulas.
pub fn decode(text: &str) -> String {
    let text = text.trim();
    let quoted = |mark: char| text.strip_prefix(mark)?.strip_suffix(mark);
    decode_unquoted(quoted('"').unwrap_or(text))
}

/// The same for dialects in which quotes are part of the text.
pub fn decode_unquoted(text: &str) -> String {
    let text = match text.strip_prefix('`').and_then(|t| t.strip_suffix('`')) {
        // Bold and italic text has no marks here.
        Some(markdown) => markdown.replace("**", "").replace("__", ""),
        None => text.to_owned(),
    };
    with_formulas(&breaks(&text)).trim().to_owned()
}

/// `<br>` in all its spellings.
fn breaks(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<br") {
        let after = rest[at + 3..].trim_start();
        let after = after.strip_prefix('/').unwrap_or(after);
        match after.strip_prefix('>') {
            Some(after) => {
                out.push_str(&rest[..at]);
                out.push('\n');
                rest = after;
            }
            None => {
                out.push_str(&rest[..at + 3]);
                rest = &rest[at + 3..];
            }
        }
    }
    out + rest
}

/// Mermaid writes formulas between double dollar signs; single ones are text.
fn with_formulas(text: &str) -> String {
    let parts: Vec<&str> = text.split("$$").collect();
    let complete = parts.len() % 2 == 1;
    if parts.len() < 2 || !complete {
        return plain(text);
    }
    let parts = parts.iter().enumerate().map(|(n, part)| match n % 2 {
        0 => plain(part),
        _ => {
            let latex = codes(part).replace("\\lt ", "<").replace("\\gt ", ">");
            format!("${}$", latex.trim())
        }
    });
    parts.collect()
}

/// Text in which no dollar sign begins a formula.
fn plain(text: &str) -> String {
    let text = codes(text);
    let is_text = |piece: &Piece| matches!(piece, Piece::Text(_));
    if math::pieces(&text).iter().all(is_text) {
        text
    } else {
        text.replace('$', "\\$")
    }
}

/// Codes such as `#quot;`, `#35;` and `&amp;`.
fn codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['#', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|end| (2..=10).contains(end));
        match end.and_then(|end| Some((code(&rest[1..end])?, end))) {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn code(name: &str) -> Option<char> {
    Some(match name.trim_start_matches('#') {
        "quot" => '"',
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "apos" => '\'',
        "nbsp" => ' ',
        "semi" => ';',
        number => char::from_u32(number.parse().ok()?).filter(|c| !c.is_control())?,
    })
}

/// A title for use between double quotes.
pub fn encode(title: &str) -> String {
    encode_with(title, "")
}

/// A title for dialects in which more signs than quotes are special.
pub fn encode_strictly(title: &str) -> String {
    encode_with(title, ":;{}")
}

/// Plain text for dialects that read it as Markdown, in which a backslash
/// disappears before many signs. After "style:" or "classDef:", Mermaid would
/// take the end off a later code.
pub fn encode_markdown(text: &str) -> String {
    or_space(coded(escape(text), "*_:\\"))
}

/// The code of a sign, in text and formulas.
pub fn push_code(out: &mut String, sign: char) {
    out.push_str(&format!("#{};", sign as u32));
}

/// Codes only for some signs.
fn encode_with(title: &str, special: &str) -> String {
    let mut out = String::new();
    for piece in math::pieces(title) {
        match piece {
            Piece::Text(text) => out.push_str(&coded(escape(&math::plain(text)), special)),
            Piece::Math(math) => {
                // `<` would begin a tag, codes do not work in formulas, and a
                // quote would end the text.
                let latex = math.latex.trim().replace('\n', " ");
                let latex = latex.replace('<', "\\lt ").replace('>', "\\gt ");
                let latex = latex.replace('"', "''").replace('#', "#35;");
                out.push_str(&coded(format!("$${latex}$$"), special));
            }
        }
    }
    or_space(out)
}

/// Mermaid does not accept empty text.
fn or_space(text: String) -> String {
    if text.is_empty() {
        " ".to_owned()
    } else {
        text
    }
}

/// Writes signs as codes in text that can have codes already.
fn coded(text: String, special: &str) -> String {
    if special.is_empty() {
        return text;
    }
    // Semicolons at the end of codes stay.
    let mut out = String::new();
    let mut in_code = false;
    for c in text.chars() {
        in_code |= c == '#';
        if special.contains(c) && !in_code {
            push_code(&mut out, c);
        } else {
            out.push(c);
        }
        in_code &= c != ';';
    }
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, c) in text.char_indices() {
        match c {
            '\n' => out.push_str("<br/>"),
            '"' => out.push_str("#quot;"),
            '#' => out.push_str("#35;"),
            '&' => out.push_str("#amp;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '`' => out.push_str("#96;"),
            // Two of them would begin a setting such as `%%{init: …}%%`.
            '%' if text[index + 1..].starts_with('%') => out.push_str("#37;"),
            // Two of them would begin a formula.
            '$' if text[index..].starts_with("$$") || text[..index].ends_with('$') => {
                out.push_str("#36;");
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
