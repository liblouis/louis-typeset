//! Flow: the translated box tree into lines of braille cells.
//!
//! Layout walks the tree and gives, in order, the lines of each run, the blocks'
//! margins and their forced page breaks. Resolving them then collapses adjacent
//! margins into the largest, as CSS does, and puts margins and page breaks only
//! before a line that follows: a page break is never the first thing, and a margin
//! before a page break is dropped.
//!
//! Lines break greedily at the break points of the translation. A word longer than the
//! line is cut at the line's end. A block's left and right margins add to those of the
//! blocks around it; `text-indent` moves the first line of each run, `text-align:
//! center` centers each line between the margins.

use crate::boxes::{Block, Content};
use crate::style::{Styles, TextAlign};
use crate::translate::Braille;

/// The blank braille cell.
pub const BLANK: char = '⠀';

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    /// A line of cells, empty for a blank line.
    Text(String),
    PageBreak,
}

/// The lines of `block`, `width` cells wide.
pub fn flow(block: &Block<Braille>, styles: &Styles, width: usize) -> Vec<Line> {
    resolve(layout(block, styles, width, 0, 0))
}

enum Event {
    Line(String),
    Margin(u32),
    PageBreak,
}

/// `left` and `right` are the margins of the blocks around `block`.
fn layout(
    block: &Block<Braille>,
    styles: &Styles,
    width: usize,
    left: usize,
    right: usize,
) -> Vec<Event> {
    let style = styles.get(block.node());
    let left = left + style.margin_left as usize;
    let right = right + style.margin_right as usize;
    let content = block.children().iter().flat_map(|content| match content {
        Content::Block(child) => layout(child, styles, width, left, right),
        Content::Run(run) => {
            let lines = break_lines(run, width, left, right, style.text_indent, style.text_align);
            lines.into_iter().map(Event::Line).collect()
        }
    });
    let before = style.page_break_before.then_some(Event::PageBreak);
    let after = style.page_break_after.then_some(Event::PageBreak);
    before
        .into_iter()
        .chain([Event::Margin(style.margin_top)])
        .chain(content)
        .chain([Event::Margin(style.margin_bottom)])
        .chain(after)
        .collect()
}

fn resolve(events: Vec<Event>) -> Vec<Line> {
    let mut lines = Vec::new();
    let (mut margin, mut page_break) = (0, false);
    for event in events {
        match event {
            Event::Margin(m) => margin = margin.max(m),
            Event::PageBreak => (margin, page_break) = (0, true),
            Event::Line(text) => {
                if page_break && !lines.is_empty() {
                    lines.push(Line::PageBreak);
                }
                lines.extend((0..margin).map(|_| Line::Text(String::new())));
                lines.push(Line::Text(text));
                (margin, page_break) = (0, false);
            }
        }
    }
    lines
}

/// The lines of a run between margins `left` and `right`, each starting with the blank
/// cells that place it.
fn break_lines(
    run: &Braille,
    width: usize,
    left: usize,
    right: usize,
    indent: i32,
    align: TextAlign,
) -> Vec<String> {
    let start = |first: bool| match first {
        true => (left as i64 + indent as i64).max(0) as usize,
        false => left,
    };
    // At least one cell, so that a word always makes progress.
    let room = |first: bool| width.saturating_sub(start(first) + right).max(1);
    let place = |cells: &[char], first: bool| {
        let pad = match align {
            TextAlign::Left => 0,
            TextAlign::Center => room(first).saturating_sub(cells.len()) / 2,
        };
        let blanks = std::iter::repeat_n(BLANK, start(first) + pad);
        blanks.chain(cells.iter().copied()).collect::<String>()
    };

    let mut lines = Vec::new();
    let mut line: Vec<char> = Vec::new();
    for (gap, word) in run.words() {
        let first = lines.is_empty();
        if !line.is_empty() && line.len() + gap.len() + word.len() <= room(first) {
            line.extend(gap.iter().chain(word));
            continue;
        }
        if !line.is_empty() {
            lines.push(place(&line, first));
        }
        let mut word = word;
        while word.len() > room(lines.is_empty()) {
            let (head, tail) = word.split_at(room(lines.is_empty()));
            lines.push(place(head, lines.is_empty()));
            word = tail;
        }
        line = word.to_vec();
    }
    if !line.is_empty() {
        lines.push(place(&line, lines.is_empty()));
    }
    lines
}

/// The lines, a page break as `<page break>`.
pub fn dump(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|line| match line {
            Line::Text(text) => format!("{text}\n"),
            Line::PageBreak => "<page break>\n".to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::translate;
    use louis::{Direction, Translator};

    /// Braille ASCII, as in BRF, for the six-dot cells U+2800 to U+283F.
    const ASCII: &str = " A1B'K2L@CIF/MSP\"E3H9O6R^DJG>NTQ,*5<-U8V.%[$+X!&;:4\\0Z7(_?W]#Y)=";

    fn ascii(text: &str) -> String {
        text.chars()
            .map(|c| match (c as u32).checked_sub(0x2800) {
                Some(dots) if dots < 64 => ASCII.as_bytes()[dots as usize] as char,
                _ => c,
            })
            .collect()
    }

    /// Lines 20 cells wide, written in braille ASCII and ending with `|`. Each fixture
    /// also holds `table.utb`, a table without includes.
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/flow", |dir, document, styles| {
            let table = std::fs::read_to_string(dir.join("table.utb")).unwrap();
            let translator = Translator::from_table_source(&table, Direction::Forward).unwrap();
            let (block, _) = translate(Block::build(document, styles), styles, &translator);
            let lines = dump(&flow(&block, styles, 20));
            lines
                .lines()
                .map(|line| format!("{}|\n", ascii(line)))
                .collect()
        });
    }
}
