//! Flow: the translated box tree into lines of braille cells.
//!
//! Layout walks the tree and gives, in order, the lines of each run, the blocks'
//! margins and their forced page breaks. Resolving them then collapses adjacent
//! margins into the largest, as CSS does, and puts margins and page breaks only
//! before a line that follows: a page break is never the first thing, and a margin
//! before a page break is dropped.
//!
//! Lines break greedily at the break points of the translation, and always at a forced
//! line break, after which the next line starts (empty for two in a row). A word that does not
//! fit is hyphenated at its last hyphenation point that leaves room for the hyphen,
//! with at least two cells on either side; a word longer than the line that cannot be
//! hyphenated is cut where the braille of a character starts, the last that fits, and
//! at the line's end only if one character's braille is longer than the line; the line
//! is marked (`Mark::Cut`), for a warning. A block's left and right margins add to those of the
//! blocks around it; `text-indent` moves the first line of each run, and with
//! `each-line` each line after a forced line break too, or with `hanging` the other
//! lines instead; `text-align: center` centers each line between the margins, `right`
//! puts it at the right one.
//!
//! A line of a run also says where it comes from, so that pagination can break it
//! again, shorter, with the rest of its run (`rebreak`): a centered line stays
//! centered between the margins, and its marks, keeps and the marks of the lines
//! after it are worked out again.
//!
//! With `line-height: n`, each line of a run is followed by n - 1 blank lines of its
//! run, its spacing, which keep with the next line as the line does and are broken
//! again with it; a page that ends on spacing drops the rest of it, as it drops blank
//! lines at the top of a page.
//!
//! An element in a named flow leaves its anchor's mark, so that pagination knows the
//! page it would be on: in text, on its line; between blocks, on the line before, as
//! it would follow that block.
//!
//! A line also carries the named page it goes on, from its block's `page`, and is as
//! wide as that page; a line on another page than the line before starts a page.
//!
//! A line also says whether a page may end after it. It may not inside a run where
//! that leaves fewer than `orphans` lines of it before the break or fewer than `widows`
//! after; inside a block with `break-inside: avoid`; and between a block with
//! `break-after: avoid` or one before a block with `break-before: avoid` and
//! the line that follows, the blank lines between them included.
//!
//! A line also says whether a volume may break before it: the `volume-break-before` and
//! `-after` values that meet there, `always` over `avoid` over `prefer`, and `avoid`
//! for every line of a block with `volume-break-inside: avoid` but its first. With a
//! margin before the line, the value goes on the margin's first blank line. A forced
//! volume break is also a page break before a right page.
//!
//! `border-top` and `border-bottom` are lines of their cell between the block's
//! margins, above and below its content, inside its vertical margins, and kept with
//! the content: margins do not collapse across them. Padding is inside the borders:
//! `padding-top` and `padding-bottom` are blank lines kept with the content, across
//! which margins do not collapse either, and `padding-left` and `padding-right` move
//! the content and the blocks inside it, not the borders. `-louis-underline` is a line
//! of its cell under the block's text, before a bottom padding and border: from the
//! leftmost cell of text on any of the block's lines, those of its child blocks
//! included, to the rightmost.
//!
//! A leader's placeholder is expanded to its cells, as many as fill the line to the
//! right margin; a second leader on a line is left out.
//!
//! A line carries marks: the named strings set on it and the ids of the elements that
//! references point to that start on it: those of the anchors in its braille, or
//! before it since the previous line.

use crate::boxes::{Block, Content};
use crate::style::{PageBreak, Style, Styles, TextAlign, TextIndent, VolumeBreak};
use crate::translate::{Braille, Word};
use std::ops::Range;
use std::rc::Rc;
use xmloxide::NodeId;

/// The blank braille cell.
pub const BLANK: char = '⠀';

/// What a line carries for pagination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// A named string and its value.
    String(String, String),
    /// The id of an element a reference points to.
    Target(String),
    /// An element taken out into a named flow, where it would be.
    InFlow(NodeId),
    /// The line ends inside a word longer than the line, which is cut.
    Cut,
}

/// Marks in the order they are set.
pub type Marks = Vec<Mark>;

#[derive(Clone)]
pub enum Line {
    Text {
        /// Empty for a blank line.
        cells: String,
        marks: Marks,
        /// Whether a page may not end after it.
        keep: bool,
        /// For a line of a run, where it comes from.
        origin: Option<Origin>,
        /// The named page it goes on, `None` for the unnamed one.
        page: Option<String>,
        /// Whether a volume may break before it.
        volume: VolumeBreak,
    },
    /// A forced page break: `Always`, `Left` or `Right`.
    PageBreak(PageBreak),
}

/// The translated box tree.
pub type Tree = Block<Braille>;

/// What all lines of a flow are laid out with: the width of a line in cells, and the
/// cells that end a hyphenated line.
#[derive(Clone)]
struct Settings {
    width: usize,
    hyphen: Rc<[char]>,
}

/// A run and how its lines are laid out: enough to break them again. Its lines share
/// it through `Rc`.
pub struct Run {
    braille: Braille,
    /// Each anchor's position in the braille, and the marks of its element.
    anchors: Vec<(usize, Marks)>,
    settings: Settings,
    left: usize,
    right: usize,
    indent: TextIndent,
    align: TextAlign,
    orphans: usize,
    widows: usize,
    /// Which breaks a block around the run avoids inside it.
    avoid: Avoid,
    /// The blank lines after each line, from `line-height`.
    spacing: u8,
}

/// Where a line of a run comes from: the run, where in it the line starts, the
/// line's number in the run from 0, and which of the line's marks are the run's own,
/// the others being set before the run or after it.
#[derive(Clone)]
pub struct Origin {
    run: Rc<Run>,
    at: Position,
    k: usize,
    own: Range<usize>,
}

/// Whether a block, or one around it, has `break-inside: avoid` and
/// `volume-break-inside: avoid`.
#[derive(Clone, Copy, Default)]
struct Avoid {
    page: bool,
    volume: bool,
}

/// The fewest cells on either side of a hyphenation.
const MIN_PART: usize = 2;

/// The lines of `block`, each as wide as `width` says for the named page it goes on;
/// a hyphenated line ends with its block's `hyphenate-character`, `hyphen` for `auto`.
pub fn flow(
    block: &Tree,
    styles: &Styles,
    width: &dyn Fn(Option<&str>) -> usize,
    hyphen: &[char],
) -> Vec<Line> {
    let hyphen: Rc<[char]> = hyphen.into();
    // TODO: hyphenate-character on an inline element; its run's block's applies
    let settings = |style: &Style| Settings {
        width: width(style.page()),
        hyphen: match style.hyphenate_character() {
            Some(cell) => Rc::new([cell]),
            None => hyphen.clone(),
        },
    };
    resolve(layout(block, styles, &settings, 0, 0, Avoid::default()))
}

#[derive(Clone)]
enum Event {
    /// A line, with its origin if it is a line of a run, a border having none, and the
    /// named page it goes on.
    Line(String, Option<Origin>, Option<String>),
    /// No page break between the line before and the line after.
    Keep,
    /// Marks of the line after.
    Marks(Marks),
    /// Marks of the line before, if there is one.
    After(Marks),
    Margin(u32),
    PageBreak(PageBreak),
    /// Whether a volume may break before the next line.
    VolumeBreak(VolumeBreak),
}

/// `settings` gives a block's settings from its style; `left` and `right` are the
/// margins of the blocks around `block`, and `avoid` the breaks they avoid inside them.
fn layout(
    block: &Tree,
    styles: &Styles,
    settings: &dyn Fn(&Style) -> Settings,
    left: usize,
    right: usize,
    avoid: Avoid,
) -> Vec<Event> {
    let style = styles.of(block.node(), block.pseudo());
    let page = style.page().map(str::to_string);
    let own = settings(style);
    let left = left + style.margin_left() as usize;
    let right = right + style.margin_right() as usize;
    // The content and the blocks inside start at the padding, the borders at the margin.
    let content_left = left + style.padding_left() as usize;
    let content_right = right + style.padding_right() as usize;
    let avoid = Avoid {
        page: avoid.page || style.avoid_break_inside(),
        volume: avoid.volume || style.avoid_volume_break_inside(),
    };
    let content = block.children().iter().flat_map(|content| match content {
        Content::Block(child) => {
            layout(child, styles, settings, content_left, content_right, avoid)
        }
        Content::Run(braille) => {
            let anchors = braille.anchors().iter();
            let run = Rc::new(Run {
                braille: braille.clone(),
                anchors: anchors
                    .map(|(p, node)| (*p, marks_of(styles, *node)))
                    .collect(),
                settings: own.clone(),
                left: content_left,
                right: content_right,
                indent: style.text_indent(),
                align: style.text_align(),
                orphans: style.orphans() as usize,
                widows: style.widows() as usize,
                avoid,
                spacing: style.line_height() - 1,
            });
            let lines = run_lines(&run, Position::default(), 0, None).unwrap_or_default();
            match lines.is_empty() {
                // An element in a named flow between blocks would be after the block
                // before it, so it marks the line before.
                true => {
                    let (in_flow, marks) = marks(&run, 0..usize::MAX)
                        .into_iter()
                        .partition(|mark| matches!(mark, Mark::InFlow(_)));
                    vec![Event::After(in_flow), Event::Marks(marks)]
                }
                false => lines
                    .into_iter()
                    .enumerate()
                    .flat_map(|(k, (text, marks, keep, at))| {
                        let origin = |own| {
                            let run = run.clone();
                            Some(Origin { run, at, k, own })
                        };
                        // The line, then its spacing: blank lines of the run, with no
                        // marks, that keep with the next as the line does.
                        let line = Event::Line(text, origin(0..marks.len()), page.clone());
                        let blank = Event::Line(String::new(), origin(0..0), page.clone());
                        let lines = [line]
                            .into_iter()
                            .chain(std::iter::repeat_n(blank, run.spacing.into()));
                        let keep = keep.then_some(Event::Keep);
                        let lines = lines.flat_map(|line| [line].into_iter().chain(keep.clone()));
                        [Event::Marks(marks)]
                            .into_iter()
                            .chain(lines)
                            .collect::<Vec<_>>()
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
            let last = content.iter().rposition(|e| matches!(e, Event::Line(..)));
            content
                .into_iter()
                .enumerate()
                .flat_map(|(i, event)| {
                    let keep = (matches!(event, Event::Line(..)) && Some(i) != last)
                        .then_some(Event::Keep);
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
    // A line of the cell between the margins, kept with the block.
    let border = |cell: Option<char>| {
        cell.map(|cell| {
            let cells = std::iter::repeat_n(BLANK, left).chain(std::iter::repeat_n(
                cell,
                own.width.saturating_sub(left + right),
            ));
            Event::Line(cells.collect(), None, page.clone())
        })
    };
    // From the leftmost cell of text on the block's lines to the rightmost.
    let text = content.iter().filter_map(|event| match event {
        Event::Line(cells, Some(_), _) if !cells.is_empty() => Some(cells),
        _ => None,
    });
    let extent = text.fold(None, |extent: Option<(usize, usize)>, cells| {
        let start = cells.chars().take_while(|&c| c == BLANK).count();
        let end = cells.chars().count();
        Some(extent.map_or((start, end), |(s, e)| (s.min(start), e.max(end))))
    });
    let underline = style.underline().zip(extent).map(|(cell, (start, end))| {
        let cells = std::iter::repeat_n(BLANK, start).chain(std::iter::repeat_n(cell, end - start));
        Event::Line(cells.collect(), None, page.clone())
    });
    // Blank lines between the borders and the content, kept with the block; they do
    // not collapse with margins.
    let padding = |count: u32| {
        std::iter::repeat_n(
            Event::Line(String::new(), None, page.clone()),
            count as usize,
        )
    };
    let top = border(style.border_top())
        .into_iter()
        .chain(padding(style.padding_top()))
        .flat_map(|b| [b, Event::Keep]);
    let bottom = underline
        .into_iter()
        .chain(padding(style.padding_bottom()))
        .chain(border(style.border_bottom()))
        .flat_map(|b| [Event::Keep, b]);
    let inside: Vec<Event> = top.chain(content).chain(bottom).collect();
    let inside = match style.avoid_volume_break_inside() {
        false => inside,
        true => {
            // `avoid` before every line but the first.
            let first = inside.iter().position(|e| matches!(e, Event::Line(..)));
            inside
                .into_iter()
                .enumerate()
                .flat_map(|(i, event)| {
                    let avoid = (matches!(event, Event::Line(..)) && Some(i) != first)
                        .then_some(Event::VolumeBreak(VolumeBreak::Avoid));
                    avoid.into_iter().chain([event])
                })
                .collect()
        }
    };
    // A forced volume break is a page break too, before a right page, where a volume
    // starts double-sided.
    let volume = |value: VolumeBreak| {
        let page_break =
            (value == VolumeBreak::Always).then_some(Event::PageBreak(PageBreak::Right));
        [Event::VolumeBreak(value)].into_iter().chain(page_break)
    };
    volume(style.volume_break_before())
        .chain(event(style.page_break_before()))
        .chain([Event::Margin(style.margin_top())])
        .chain(inside)
        .chain(event(style.page_break_after()))
        .chain(volume(style.volume_break_after()))
        .chain([Event::Margin(style.margin_bottom())])
        .collect()
}

fn resolve(events: Vec<Event>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let (mut margin, mut page_break, mut strings) = (0, None, Vec::new());
    // Whether a volume may break before the next line.
    let mut volume = VolumeBreak::Auto;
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
            Event::VolumeBreak(new) => volume = volume.and(new),
            Event::Marks(set) => strings.extend(set),
            Event::After(set) => match lines.last_mut() {
                Some(Line::Text { marks, .. }) => marks.extend(set),
                _ => strings.extend(set),
            },
            Event::Line(text, origin, page) => {
                // A line on another named page than the one before starts a page.
                let last_page = lines.iter().rev().find_map(|line| match line {
                    Line::Text { page, .. } => Some(page),
                    Line::PageBreak(_) => None,
                });
                if last_page.is_some_and(|last| *last != page) {
                    page_break = page_break.or(Some(PageBreak::Always));
                    keep = false;
                }
                if let Some(Line::Text { keep: last, .. }) = lines.last_mut() {
                    *last = keep;
                }
                if let Some(page_break) = page_break
                    && !lines.is_empty()
                {
                    lines.push(Line::PageBreak(page_break));
                }
                // The value goes to the first line, a margin's if there is one.
                let mut pending = std::mem::take(&mut volume);
                let mut first = || std::mem::take(&mut pending);
                let blank = |volume| Line::Text {
                    cells: String::new(),
                    marks: Vec::new(),
                    keep,
                    origin: None,
                    page: page.clone(),
                    volume,
                };
                for _ in 0..margin {
                    lines.push(blank(first()));
                }
                // The run's own marks come last.
                let origin = origin.map(|origin| Origin {
                    own: strings.len() - origin.own.len()..strings.len(),
                    ..origin
                });
                let marks = std::mem::take(&mut strings);
                lines.push(Line::Text {
                    cells: text,
                    marks,
                    keep: false,
                    origin,
                    page,
                    volume: first(),
                });
                (margin, page_break, keep) = (0, None, false);
            }
        }
    }
    // Strings set after the last line with cells belong to it.
    if let Some(Line::Text { marks, .. }) = lines
        .iter_mut()
        .rev()
        .find(|l| matches!(l, Line::Text { cells, .. } if !cells.is_empty()))
    {
        marks.extend(strings);
    }
    lines
}

/// The lines of a run that take the place of the first of `lines` and the run's
/// lines after it, broken again so that the first ends before cell `limit`, and how
/// many lines they replace; `None` if the first is not a line of a run, or if no part
/// of it fits before `limit` but by cutting a word.
pub fn rebreak(lines: &[Line], limit: usize) -> Option<(Vec<Line>, usize)> {
    let Some(Line::Text {
        cells,
        marks: first_marks,
        origin: Some(first),
        page,
        volume: first_volume,
        ..
    }) = lines.first()
    else {
        return None;
    };
    // A blank line of the run's spacing has nothing to break.
    if cells.is_empty() {
        return None;
    }
    let run = &first.run;
    let ours =
        |line: &Line| matches!(line, Line::Text { origin: Some(o), .. } if Rc::ptr_eq(&o.run, run));
    let count = lines.iter().take_while(|line| ours(line)).count();
    let keep_of = |line: &Line| matches!(line, Line::Text { keep: true, .. });
    // The keep after the run, on its last line, its spacing's if it has any.
    let final_keep = keep_of(&lines[count - 1]);
    let Some(Line::Text {
        marks: last_marks,
        keep: last_keep,
        origin: Some(last),
        ..
    }) = lines[..count]
        .iter()
        .rfind(|line| matches!(line, Line::Text { cells, .. } if !cells.is_empty()))
    else {
        unreachable!("the run's first line has cells");
    };
    // Marks set before the run and after it stay on its first and last line.
    let before = &first_marks[..first.own.start];
    let after = &last_marks[last.own.end..];
    let new = run_lines(run, first.at, first.k, Some(limit))?;
    let n = new.len();
    // The first line keeps what it had; a volume avoids breaking before the others if
    // a block around the run avoids it inside.
    let inner = match run.avoid.volume {
        true => VolumeBreak::Avoid,
        false => VolumeBreak::Auto,
    };
    let mut lines = Vec::new();
    for (i, (text, own, keep, at)) in new.into_iter().enumerate() {
        let is_last = i + 1 == n;
        let before = if i == 0 { before } else { &[] };
        let after = if is_last { after } else { &[] };
        let marks: Marks = before.iter().chain(&own).chain(after).cloned().collect();
        let keep = match is_last {
            true => *last_keep,
            false => keep || run.avoid.page,
        };
        let k = first.k + i;
        let origin = |own| {
            let run = run.clone();
            Some(Origin { run, at, k, own })
        };
        let own = before.len()..before.len() + own.len();
        lines.push(Line::Text {
            cells: text,
            marks,
            keep,
            origin: origin(own),
            page: page.clone(),
            volume: if i == 0 { *first_volume } else { inner },
        });
        // Its spacing, as `layout` lays it out.
        for s in 0..run.spacing {
            lines.push(Line::Text {
                cells: String::new(),
                marks: Vec::new(),
                keep: match is_last && s + 1 == run.spacing {
                    true => final_keep,
                    false => keep,
                },
                origin: origin(0..0),
                page: page.clone(),
                volume: inner,
            });
        }
    }
    Some((lines, count))
}

/// The lines of `run` from `at`, which starts its `k`th line, the first ending
/// before cell `limit` if given: each with its marks, whether orphans or widows keep
/// it with the next, and where it starts. `None` if the first line cannot end before
/// `limit` without cutting a word.
fn run_lines(
    run: &Run,
    at: Position,
    k: usize,
    limit: Option<usize>,
) -> Option<Vec<(String, Marks, bool, Position)>> {
    let words = run.braille.words();
    let lines = break_lines(run, &words, at, k == 0, limit)?;
    let offset = |p: Position| words[p.word].start + p.offset;
    // A line's anchors are those from its start to the next line's.
    let ends: Vec<usize> = lines
        .iter()
        .skip(1)
        .map(|(_, at, _)| offset(*at))
        .chain([usize::MAX])
        .collect();
    let n = k + lines.len();
    // A break after line k leaves k + 1 lines before it and n - k - 1 after.
    let keep = |k: usize| k + 1 < n && (k + 1 < run.orphans || n - k - 1 < run.widows);
    let lines = lines
        .into_iter()
        .zip(ends)
        .enumerate()
        .map(|(i, ((text, at, cut), end))| {
            let mut line_marks = marks(run, offset(at)..end);
            if cut {
                line_marks.push(Mark::Cut);
            }
            (text, line_marks, keep(k + i), at)
        })
        .collect();
    Some(lines)
}

/// The marks of the anchors of `run` in `range` of its braille.
fn marks(run: &Run, range: Range<usize>) -> Marks {
    let anchors = run.anchors.iter().filter(|(p, _)| range.contains(p));
    anchors.flat_map(|(_, marks)| marks.clone()).collect()
}

/// The marks of an anchor's element: the named strings it sets, its id if a
/// reference points to it, and itself if it is in a named flow.
fn marks_of(styles: &Styles, element: NodeId) -> Marks {
    let strings = styles.strings(element).iter();
    let strings = strings.map(|(n, v)| Mark::String(n.clone(), v.clone()));
    let target = styles.target(element);
    let in_flow = styles.get(element).flow().is_some();
    strings
        .chain(target.map(|id| Mark::Target(id.to_string())))
        .chain(in_flow.then_some(Mark::InFlow(element)))
        .collect()
}

/// The lines of `run`, whose braille cut into words is `words`, from `at`, each
/// starting with the blank cells that place it, where each starts, and whether it
/// ends inside a word that is cut. `first` if
/// `at` starts the run's first line. If `limit` is given, the first line ends before
/// that cell, `None` if it cannot without cutting a word; a centered line stays
/// centered between the margins.
fn break_lines(
    run: &Run,
    words: &[Word],
    at: Position,
    first: bool,
    limit: Option<usize>,
) -> Option<Vec<(String, Position, bool)>> {
    // Whether the line starting at `line_start` is indented: the run's first
    // (`run_first`), and with `each-line` one after a forced line break; with
    // `hanging` the others.
    let is_indented = |line_start: Position, run_first: bool| {
        let word = words.get(line_start.word);
        let after_break = line_start.offset == 0 && word.is_some_and(|w| w.forced);
        (run_first || run.indent.each_line && after_break) != run.indent.hanging
    };
    let start = |indented: bool| match indented {
        true => (run.left as i64 + run.indent.cells as i64).max(0) as usize,
        false => run.left,
    };
    // At least one cell, so that a word always makes progress.
    let room = |indented: bool| {
        run.settings
            .width
            .saturating_sub(start(indented) + run.right)
            .max(1)
    };
    // The line's cells filled to at most `fill`, placed in `place` cells.
    let place = |cells: &[char], indented: bool, fill: usize, place: usize| {
        let cells = expand(&run.braille, cells, fill);
        let pad = match run.align {
            TextAlign::Left => 0,
            TextAlign::Center => place.saturating_sub(cells.len()) / 2,
            TextAlign::Right => place.saturating_sub(cells.len()),
        };
        let blanks = std::iter::repeat_n(BLANK, start(indented) + pad);
        blanks.chain(cells).collect::<String>()
    };

    if words.iter().all(|word| word.cells.is_empty()) {
        return Some(Vec::new());
    }
    // The first line's room to fill, and to place it in.
    let first_indented = is_indented(at, first);
    let whole = room(first_indented);
    let (fill, room_first) = match limit {
        None => (whole, whole),
        Some(limit) => {
            let free = limit.saturating_sub(start(first_indented)).min(whole);
            match run.align {
                // The longest line that, centered in the whole room, ends in time.
                TextAlign::Center => {
                    let fits = |n: usize| (whole - n) / 2 + n <= free;
                    ((0..=free).rev().find(|&n| fits(n)).unwrap_or(0), whole)
                }
                _ => (free, free),
            }
        }
    };
    if fill == 0 {
        return None;
    }
    let (cells, mut next, cut) = fill_line(words, at, fill, &run.settings.hyphen);
    if cut && limit.is_some() {
        return None;
    }
    let mut lines = vec![(place(&cells, first_indented, fill, room_first), at, cut)];
    while next.word < words.len() {
        let line_indented = is_indented(next, false);
        let line_room = room(line_indented);
        let (cells, after, line_cut) = fill_line(words, next, line_room, &run.settings.hyphen);
        lines.push((
            place(&cells, line_indented, line_room, line_room),
            next,
            line_cut,
        ));
        next = after;
    }
    Some(lines)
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
pub struct Position {
    word: usize,
    offset: usize,
}

/// The cells of the line that starts at `at`, at most `room` of them unless a word is
/// cut, where the next line starts, and whether a word is cut. The line takes the
/// whole words that fit, up to a forced line break; then the first part of the next word, hyphenated, if it has
/// a hyphenation point that fits; and if not even one word fits, the cut first part
/// of that word.
fn fill_line(
    words: &[Word],
    at: Position,
    room: usize,
    hyphen: &[char],
) -> (Vec<char>, Position, bool) {
    // What each word adds to the line: the first one without the space before it.
    let piece = |k: usize| -> (&[char], &[char]) {
        let word = &words[k];
        match k == at.word {
            true => (&[], &word.cells[at.offset..]),
            false => (word.gap, word.cells),
        }
    };
    // The words up to the next forced line break.
    let end = (at.word + 1..words.len())
        .find(|&k| words[k].forced)
        .unwrap_or(words.len());
    let used: Vec<usize> = (at.word..end)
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
    if whole == end {
        return (cells(whole), next, false);
    }

    // The word that does not fit.
    let (gap, word) = piece(whole);
    let offset = if whole == at.word { at.offset } else { 0 };
    let before = used.last().copied().unwrap_or(0) + gap.len();
    // It ends the line if only the blank cells it ends with do not fit: spaces kept by
    // `white-space: pre-wrap` hang at the end of a line.
    let trimmed = word.len() - word.iter().rev().take_while(|&&c| c == BLANK).count();
    if trimmed < word.len() && before + trimmed <= room {
        let line = cells(whole)
            .into_iter()
            .chain(gap.iter().chain(&word[..trimmed]).copied());
        let next = Position {
            word: whole + 1,
            offset: 0,
        };
        return (line.collect(), next, false);
    }
    let point = words[whole]
        .hyphens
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
            (line, next, false)
        }
        None if whole > at.word => (cells(whole), next, false),
        None => {
            // Where the braille of a character starts, the last that fits; the line's
            // end only if none does, a character's braille being longer than the line.
            let cut = words[whole]
                .cuts
                .iter()
                .rev()
                .filter(|&&c| c > offset)
                .map(|c| c - offset)
                .find(|&c| c <= room)
                .unwrap_or(room);
            let next = Position {
                word: whole,
                offset: offset + cut,
            };
            (word[..cut].to_vec(), next, true)
        }
    }
}

/// The lines, a page break as `<page break>`.
#[cfg(test)]
pub fn dump(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|line| match line {
            Line::Text { cells, .. } => format!("{cells}\n"),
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
        crate::fixtures::run("tests/flow", |dir, document, styles, _| {
            let table = std::fs::read_to_string(dir.join("table.utb")).unwrap();
            let translator = Translator::from_table_source(&table, Direction::Forward).unwrap();
            let (block, _) = translate(
                document,
                &Block::build(document, styles),
                styles,
                &translator,
                &|_| None,
            );
            let hyphen: Vec<char> = translator.translate("-").chars().collect();
            crate::fixtures::ascii(&dump(&flow(&block, styles, &|_| 20, &hyphen)))
        });
    }
}
