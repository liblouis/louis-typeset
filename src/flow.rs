//! Flow: the translated box tree into lines of braille cells.
//!
//! Layout walks the tree and gives, in order, the lines of each run, the blocks'
//! margins and their forced page breaks. Resolving them then collapses adjacent
//! margins into the largest, as CSS does, and puts margins and page breaks only
//! before a line that follows: a page break is never the first thing, and a margin
//! before a page break is dropped.
//!
//! Lines break greedily at the break points of the translation. A word that does not
//! fit is hyphenated at its last hyphenation point that leaves room for the hyphen,
//! with at least two cells on either side; a word longer than the line that cannot be
//! hyphenated is cut at the line's end. A block's left and right margins add to those of the
//! blocks around it; `text-indent` moves the first line of each run, `text-align:
//! center` centers each line between the margins, `right` puts it at the right one.
//!
//! A line also says whether a page may end after it. It may not inside a run where
//! that leaves fewer than `orphans` lines of it before the break or fewer than `widows`
//! after; inside a block with `page-break-inside: avoid`; and between a block with
//! `page-break-after: avoid` or one before a block with `page-break-before: avoid` and
//! the line that follows, the blank lines between them included.
//!
//! A leader's placeholder is expanded to its cells, as many as fill the line to the
//! right margin; a second leader on a line is left out.
//!
//! A line carries marks: the named strings set on it and the ids of the elements that
//! references point to that start on it: those of the anchors in its braille, or
//! before it since the previous line.

use crate::boxes::{Block, Content};
use crate::style::{PageBreak, Styles, TextAlign};
use crate::translate::{Braille, Word};

/// The blank braille cell.
pub const BLANK: char = '⠀';

/// What a line carries for pagination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// A named string and its value.
    String(String, String),
    /// The id of an element a reference points to.
    Target(String),
}

/// Marks in the order they are set.
pub type Marks = Vec<Mark>;

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    /// A line of cells, empty for a blank line, its marks, and whether a page may
    /// not end after it.
    Text(String, Marks, bool),
    /// A forced page break: `Always`, `Left` or `Right`.
    PageBreak(PageBreak),
}

/// The fewest cells on either side of a hyphenation.
const MIN_PART: usize = 2;

/// The lines of `block`, `width` cells wide; `hyphen` ends a hyphenated line.
pub fn flow(block: &Block<Braille>, styles: &Styles, width: usize, hyphen: &[char]) -> Vec<Line> {
    resolve(layout(block, styles, width, hyphen, 0, 0))
}

enum Event {
    Line(String),
    /// No page break between the line before and the line after.
    Keep,
    Marks(Marks),
    Margin(u32),
    PageBreak(PageBreak),
}

/// `left` and `right` are the margins of the blocks around `block`.
fn layout(
    block: &Block<Braille>,
    styles: &Styles,
    width: usize,
    hyphen: &[char],
    left: usize,
    right: usize,
) -> Vec<Event> {
    let style = styles.of(block.node(), block.pseudo());
    let left = left + style.margin_left() as usize;
    let right = right + style.margin_right() as usize;
    let content = block.children().iter().flat_map(|content| match content {
        Content::Block(child) => layout(child, styles, width, hyphen, left, right),
        Content::Run(run) => {
            let lines = break_lines(
                run,
                width,
                hyphen,
                left,
                right,
                style.text_indent(),
                style.text_align(),
            );
            // Each line takes the anchors from its start to the next line's.
            let starts: Vec<usize> = lines.iter().skip(1).map(|(_, start)| *start).collect();
            let line = |p: usize| starts.partition_point(|&start| start <= p);
            let strings = |k: usize| -> Marks {
                let anchors = run.anchors().iter().filter(|(p, _)| line(*p) == k);
                anchors
                    .flat_map(|(_, node)| {
                        let strings = styles.strings(*node).iter();
                        let strings = strings.map(|(n, v)| Mark::String(n.clone(), v.clone()));
                        let target = styles.target(*node).map(|id| Mark::Target(id.to_string()));
                        strings.chain(target)
                    })
                    .collect()
            };
            // A break after line k leaves k + 1 lines before it and n - k - 1 after.
            let n = lines.len();
            let keep = |k: usize| {
                k + 1 < n
                    && (k + 1 < style.orphans() as usize || n - k - 1 < style.widows() as usize)
            };
            match lines.is_empty() {
                true => vec![Event::Marks(strings(0))],
                false => lines
                    .into_iter()
                    .enumerate()
                    .flat_map(|(k, (text, _))| {
                        let keep = keep(k).then_some(Event::Keep);
                        [Event::Marks(strings(k)), Event::Line(text)]
                            .into_iter()
                            .chain(keep)
                    })
                    .collect(),
            }
        }
    });
    let content: Vec<Event> = content.collect();
    let content = match style.avoid_break_inside() {
        false => content,
        true => {
            // A keep after every line but the last.
            let last = content.iter().rposition(|e| matches!(e, Event::Line(_)));
            content
                .into_iter()
                .enumerate()
                .flat_map(|(i, event)| {
                    let keep =
                        (matches!(event, Event::Line(_)) && Some(i) != last).then_some(Event::Keep);
                    [event].into_iter().chain(keep)
                })
                .collect()
        }
    };
    let event = |page_break: PageBreak| match page_break {
        PageBreak::Auto => None,
        PageBreak::Avoid => Some(Event::Keep),
        page_break => Some(Event::PageBreak(page_break)),
    };
    event(style.page_break_before())
        .into_iter()
        .chain([Event::Margin(style.margin_top())])
        .chain(content)
        .chain(event(style.page_break_after()))
        .chain([Event::Margin(style.margin_bottom())])
        .collect()
}

fn resolve(events: Vec<Event>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let (mut margin, mut page_break, mut strings) = (0, None, Vec::new());
    // Whether the page may not end between the last line and the next.
    let mut keep = false;
    for event in events {
        match event {
            Event::Margin(m) => margin = margin.max(m),
            // A break to a side wins over a plain one at the same place.
            Event::PageBreak(new) => {
                let side = page_break.filter(|_| new == PageBreak::Always);
                (margin, page_break, keep) = (0, side.or(Some(new)), false)
            }
            Event::Keep => keep = page_break.is_none(),
            Event::Marks(set) => strings.extend(set),
            Event::Line(text) => {
                if let Some(Line::Text(_, _, last)) = lines.last_mut() {
                    *last = keep;
                }
                if let Some(page_break) = page_break
                    && !lines.is_empty()
                {
                    lines.push(Line::PageBreak(page_break));
                }
                lines.extend((0..margin).map(|_| Line::Text(String::new(), Vec::new(), keep)));
                lines.push(Line::Text(text, std::mem::take(&mut strings), false));
                (margin, page_break, keep) = (0, None, false);
            }
        }
    }
    // Strings set after the last line belong to it.
    if let Some(Line::Text(_, last, _)) =
        lines.iter_mut().rev().find(|l| matches!(l, Line::Text(..)))
    {
        last.extend(strings);
    }
    lines
}

/// The lines of a run between margins `left` and `right`, each starting with the blank
/// cells that place it, and where in the run's braille each starts.
fn break_lines(
    run: &Braille,
    width: usize,
    hyphen: &[char],
    left: usize,
    right: usize,
    indent: i32,
    align: TextAlign,
) -> Vec<(String, usize)> {
    let start = |first: bool| match first {
        true => (left as i64 + indent as i64).max(0) as usize,
        false => left,
    };
    // At least one cell, so that a word always makes progress.
    let room = |first: bool| width.saturating_sub(start(first) + right).max(1);
    let place = |cells: &[char], first: bool| {
        let cells = expand(run, cells, room(first));
        let cells = cells.as_slice();
        let pad = match align {
            TextAlign::Left => 0,
            TextAlign::Center => room(first).saturating_sub(cells.len()) / 2,
            TextAlign::Right => room(first).saturating_sub(cells.len()),
        };
        let blanks = std::iter::repeat_n(BLANK, start(first) + pad);
        blanks.chain(cells.iter().copied()).collect::<String>()
    };

    let words = run.words();
    if words.iter().all(|(_, word, ..)| word.is_empty()) {
        return Vec::new();
    }
    let first = fill(&words, Position::default(), room(true), hyphen);
    std::iter::successors(Some((first, true)), |((_, at), _)| {
        (at.word < words.len()).then(|| (fill(&words, *at, room(false), hyphen), false))
    })
    .scan(Position::default(), |at, ((cells, next), first)| {
        let start = words[at.word].3 + at.offset;
        *at = next;
        Some((place(&cells, first), start))
    })
    .collect()
}

/// `cells` with its first leader filling the line to `room` cells, at least one, and
/// any other leader left out.
fn expand(run: &Braille, cells: &[char], room: usize) -> Vec<char> {
    let is_leader = |cell: &char| run.leader(*cell).is_some();
    let Some(at) = cells.iter().position(is_leader) else {
        return cells.to_vec();
    };
    let fill = room.saturating_sub(cells.len()) + 1;
    let pattern = run.leader(cells[at]).unwrap_or_default();
    let leader = pattern.iter().copied().cycle().take(fill);
    let after = cells[at + 1..]
        .iter()
        .copied()
        .filter(|cell| !is_leader(cell));
    cells[..at]
        .iter()
        .copied()
        .chain(leader)
        .chain(after)
        .collect()
}

/// Where a line starts: a word, and how many of its cells are on earlier lines.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Position {
    word: usize,
    offset: usize,
}

/// The cells of the line that starts at `at`, at most `room` of them unless a word is
/// cut, and where the next line starts. The line takes the whole words that fit; then
/// the first part of the next word, hyphenated, if it has a hyphenation point that
/// fits; and if not even one word fits, the cut first part of that word.
fn fill(words: &[Word], at: Position, room: usize, hyphen: &[char]) -> (Vec<char>, Position) {
    // What each word adds to the line: the first one without the space before it.
    let piece = |k: usize| -> (&[char], &[char]) {
        let (gap, word, ..) = &words[k];
        match k == at.word {
            true => (&[], &word[at.offset..]),
            false => (gap, word),
        }
    };
    let used: Vec<usize> = (at.word..words.len())
        .scan(0, |used, k| {
            let (gap, word) = piece(k);
            *used += gap.len() + word.len();
            Some(*used)
        })
        .take_while(|&used| used <= room)
        .collect();
    let whole = at.word + used.len();
    let cells = |end: usize| -> Vec<char> {
        (at.word..end)
            .flat_map(|k| {
                let (gap, word) = piece(k);
                gap.iter().chain(word)
            })
            .copied()
            .collect()
    };
    let next = Position {
        word: whole,
        offset: 0,
    };
    if whole == words.len() {
        return (cells(whole), next);
    }

    // The word that does not fit.
    let (gap, word) = piece(whole);
    let offset = if whole == at.word { at.offset } else { 0 };
    let before = used.last().copied().unwrap_or(0) + gap.len();
    let point = words[whole]
        .2
        .iter()
        .rev()
        .filter(|&&h| h > offset)
        .map(|h| h - offset)
        .find(|&h| {
            h >= MIN_PART && word.len() - h >= MIN_PART && before + h + hyphen.len() <= room
        });
    match point {
        Some(h) => {
            let line = cells(whole)
                .into_iter()
                .chain(gap.iter().chain(&word[..h]).copied());
            let line = line.chain(hyphen.iter().copied()).collect();
            let next = Position {
                word: whole,
                offset: offset + h,
            };
            (line, next)
        }
        None if whole > at.word => (cells(whole), next),
        None => {
            let next = Position {
                word: whole,
                offset: offset + room,
            };
            (word[..room].to_vec(), next)
        }
    }
}

/// The lines, a page break as `<page break>`.
#[cfg(test)]
pub fn dump(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|line| match line {
            Line::Text(text, _, _) => format!("{text}\n"),
            Line::PageBreak(PageBreak::Always) => "<page break>\n".to_string(),
            Line::PageBreak(side) => format!("<page break {side:?}>\n").to_lowercase(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::translate;
    use louis::{Direction, Translator};

    /// Lines 20 cells wide, written in braille ASCII and ending with `|`. Each fixture
    /// also holds `table.utb`, a table without includes.
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/flow", |dir, document, styles| {
            let table = std::fs::read_to_string(dir.join("table.utb")).unwrap();
            let translator = Translator::from_table_source(&table, Direction::Forward).unwrap();
            let (block, _) = translate(
                &Block::build(document, styles),
                styles,
                &translator,
                &Default::default(),
            );
            let hyphen: Vec<char> = translator.translate("-").chars().collect();
            crate::fixtures::ascii(&dump(&flow(&block, styles, 20, &hyphen)))
        });
    }
}
