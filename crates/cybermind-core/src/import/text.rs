use super::OutlineBuilder;
use crate::model::TopicTree;

/// One topic per line, nested by leading tabs or spaces.
pub fn plain_text(text: &str, title: &str) -> TopicTree {
    let mut outline = OutlineBuilder::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        outline.push(indentation(line), TopicTree::new(line.trim()));
    }
    outline.finish(title)
}

/// Width of the leading whitespace, a tab counting as four columns.
pub(crate) fn indentation(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}
