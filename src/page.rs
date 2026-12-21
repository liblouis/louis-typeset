//! Pages: the `@page` rule, and the lines of the flow cut into pages.
//!
//! `@page` supports `size: <width> <height>` in cells and lines (40 25 if not given),
//! `margin-top` and `margin-bottom` in lines, and the margin boxes `@top-left`,
//! `@top-center`, `@top-right`, `@bottom-left`, `@bottom-center` and `@bottom-right`,
//! in the first line of the top margin or the last line of the bottom margin. With no
//! bottom margin, a lone `@bottom-right` (the other bottom boxes without content) is
//! drawn on the body's last line instead, which it shares with the text. Their
//! `content` is strings, `counter(page)`, `counter(volume)`, `counter(volumes)` and
//! `string(name)`, translated together, or
//! `none`. `@page :left` and `@page :right` take margin boxes for left and right pages,
//! over those of `@page`, and `@page :first` for the first page of a volume, over
//! those: the first of its front matter if it has any, else of its share of the book.
//! A named page, such as `@page front` and `@page front:left`, for the pages an element's
//! `page` property or `@volume`'s `@begin` or `@end` names, takes those of the rules
//! without a name and its own over them, and its own size and margins. Each page is of
//! the named page of its first line, a blank one of the page after it.
//!
//! Pages are double-sided if the embosser is asked to emboss both sides: then odd pages
//! are right pages and even ones left pages, and a page break to a side starts a blank
//! page first if need be. Single-sided, every page is a right page. A blank page is
//! counted, and has the margin boxes of its side unless `@page :blank` gives others,
//! as Braille CSS says; `string()` there gives the value the page starts with.
//!
//! `string(name)` is a named string, as in Braille CSS, with its policy: `first` (the
//! default) is the first value set on the page, `start` the first one if it is set on
//! the page's first line, and `last` the last one; otherwise each is the last value set
//! on an earlier page, or nothing. `start-except-last` is what `start` gives if another
//! value is set on the page after it, else nothing, and `last-except-start` the last
//! value set after the one `start` takes, else nothing: together they give a range of
//! print pages, "3-4". Each may be written with `page-` before it; the `spread-` ones
//! are not supported. `first-except`, from CSS GCPM, is nothing on a page that sets
//! a value, and the last value set on an earlier page otherwise: a running head left
//! off the page whose heading sets it.
//!
//! Typesetting lays out and paginates the book until the page each reference points
//! to is the page it was laid out with, at most `PASSES` times: a reference's number
//! can move text to another page, and with it another target.
//!
//! A line that would be on the shared last line and does not fit beside the box is
//! broken again, shorter, with the rest of its run, if the page may still end after
//! it; otherwise it starts the next page, and so does a line that cannot be broken
//! shorter without cutting a word.
//!
//! A page ends when its body is full or at a forced page break. A full page ends
//! earlier, at its last line a page may end after, if the line that fills it may not
//! end a page; if it has no such line, it ends full. Blank lines at the top of a page
//! are dropped after a page that ended without a forced break, and kept after one, as
//! CSS keeps margins at forced breaks only.

use crate::boxes::{Block, Inline};
use crate::css::{Declaration, PageRule};
use crate::flow::{BLANK, Line, Mark, flow, rebreak};
use crate::style::{PageBreak, Reference, Styles, Stylesheet, VolumeBreak};
use crate::translate::translate;
use crate::volume::{Area, Start};
use xmloxide::{Document, NodeId};

use louis::Translator;
use std::collections::{BTreeMap, BTreeSet};

/// What layout found out: the number of the page each target is on, by id, and the
/// page each element in a named flow would be on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    pages: BTreeMap<String, usize>,
    in_flow: BTreeMap<NodeId, usize>,
}

/// The pages of a volume, each its lines.
pub type Volume = Vec<Vec<String>>;

/// A line that ends inside a word that is cut.
pub struct Cut {
    /// Its page, counted from 0.
    page: usize,
    /// Its row on the page, counted from 1.
    row: usize,
}

/// The most layouts of the book before typesetting gives up on settling the pages.
const PASSES: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    width: usize,
    height: usize,
    margin_top: usize,
    margin_bottom: usize,
    /// The margin boxes of left pages and of right pages.
    left: Boxes,
    right: Boxes,
    duplex: bool,
}

/// The margin boxes of the pages of one side, by [`Kind`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Boxes {
    plain: Vec<MarginBox>,
    first: Vec<MarginBox>,
    blank: Vec<MarginBox>,
}

impl Boxes {
    fn of(&self, kind: Kind) -> &[MarginBox] {
        match kind {
            Kind::Plain => &self.plain,
            Kind::First => &self.first,
            Kind::Blank => &self.blank,
        }
    }

    fn of_mut(&mut self, kind: Kind) -> &mut Vec<MarginBox> {
        match kind {
            Kind::Plain => &mut self.plain,
            Kind::First => &mut self.first,
            Kind::Blank => &mut self.blank,
        }
    }
}

/// What a page is, besides left or right, for the margin boxes it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    /// The first page of a volume, `@page :first`.
    First,
    /// A page left empty by a page break to a side, `@page :blank`.
    Blank,
}

/// A margin box: where it goes and what it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MarginBox {
    top: bool,
    align: Align,
    content: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    String(String),
    PageNumber,
    /// `counter(volume)` and `counter(volumes)`.
    Volume,
    Volumes,
    /// A named string and its policy.
    Named(String, Policy),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Policy {
    First,
    Start,
    Last,
    StartExceptLast,
    LastExceptStart,
    FirstExcept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            width: 40,
            height: 25,
            margin_top: 0,
            margin_bottom: 0,
            left: Boxes::default(),
            right: Boxes::default(),
            duplex: false,
        }
    }
}

impl Page {
    /// The width of a page in cells.
    pub fn width(&self) -> usize {
        self.width
    }

    /// The height of a page in lines.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Whether pages are double-sided.
    pub fn duplex(&self) -> bool {
        self.duplex
    }

    /// The page, double-sided or not.
    pub fn with_duplex(self, duplex: bool) -> Page {
        Page { duplex, ..self }
    }

    /// The page the `@page` rules give, or the page named `name`, later declarations
    /// winning, those of `:left` and `:right` over those of none, those of `:first`
    /// (the first page of a volume) and `:blank` (a page left empty by a page break to
    /// a side) over those, and those of the name over those without, as in CSS Paged
    /// Media, with a warning for everything not supported.
    pub fn from_rules(rules: &[PageRule], name: Option<&str>) -> (Page, Vec<String>) {
        let mut page = Page::default();
        let mut warnings = Vec::new();
        let rules: Vec<(String, &PageRule)> = rules
            .iter()
            .filter(|rule| rule.name() == "page")
            .map(|rule| (rule.prelude().split_whitespace().collect(), rule))
            .collect();
        let names = std::iter::once("").chain(name);
        let preludes: Vec<String> = names
            .flat_map(|name| {
                ["", ":left", ":right", ":first", ":blank"].map(|pseudo| format!("{name}{pseudo}"))
            })
            .collect();
        let cascade = preludes.iter().flat_map(|prelude| {
            let rules = rules.iter().filter(move |(p, _)| p == prelude);
            rules.map(move |(_, rule)| (prelude.as_str(), *rule))
        });
        for (prelude, rule) in cascade {
            match prelude.contains(':') {
                false => page.read_declarations(rule.declarations(), &mut warnings),
                true => warnings.extend(rule.declarations().iter().map(|d| {
                    format!(
                        "@page {prelude}: unsupported declaration {}: {}",
                        d.name(),
                        d.value()
                    )
                })),
            }
            for (name, declarations) in rule.at_rules() {
                page.read_margin_box(prelude, name, declarations, &mut warnings);
            }
        }
        for (_, rule) in rules.iter().filter(|(prelude, _)| !supported(prelude)) {
            warnings.push(format!(
                "@page {}: page selectors other than names, :left, :right, :first and :blank are not supported",
                rule.prelude()
            ));
        }
        let boxes = || {
            let sides = [&page.left, &page.right];
            sides
                .into_iter()
                .flat_map(|side| side.plain.iter().chain(&side.first).chain(&side.blank))
        };
        // With no bottom margin, `@bottom-right` shares the body's last line.
        let shares = |b: &MarginBox| !b.top && (b.align == Align::Right || b.content.is_empty());
        for (margin, side) in [(page.margin_top, true), (page.margin_bottom, false)] {
            if margin == 0 && boxes().any(|b| b.top == side && !shares(b)) {
                let name = if side { "margin-top" } else { "margin-bottom" };
                warnings.push(format!("@page: the margin boxes have no room, {name} is 0"));
            }
        }
        (page, warnings)
    }

    fn read_declarations(&mut self, declarations: &[Declaration], warnings: &mut Vec<String>) {
        for d in declarations {
            let lines = || d.value().parse::<usize>().ok();
            let size: Vec<_> = d
                .value()
                .split_whitespace()
                .map(str::parse::<usize>)
                .collect();
            match (d.name(), size.as_slice()) {
                ("size", [Ok(width), Ok(height)]) => (self.width, self.height) = (*width, *height),
                ("margin-top", _) if lines().is_some() => self.margin_top = lines().unwrap(),
                ("margin-bottom", _) if lines().is_some() => self.margin_bottom = lines().unwrap(),
                _ => warnings.push(format!(
                    "@page: unsupported declaration {}: {}",
                    d.name(),
                    d.value()
                )),
            }
        }
    }

    fn read_margin_box(
        &mut self,
        prelude: &str,
        name: &str,
        declarations: &[Declaration],
        warnings: &mut Vec<String>,
    ) {
        let position = match name {
            "top-left" => (true, Align::Left),
            "top-center" => (true, Align::Center),
            "top-right" => (true, Align::Right),
            "bottom-left" => (false, Align::Left),
            "bottom-center" => (false, Align::Center),
            "bottom-right" => (false, Align::Right),
            _ => {
                warnings.push(format!("@page: unsupported margin box @{name}"));
                return;
            }
        };
        for d in declarations {
            match (d.name(), content(d.value())) {
                ("content", Some(content)) => {
                    let margin_box = MarginBox {
                        top: position.0,
                        align: position.1,
                        content,
                    };
                    let sides = match prelude {
                        _ if prelude.ends_with(":left") => vec![&mut self.left],
                        _ if prelude.ends_with(":right") => vec![&mut self.right],
                        _ => vec![&mut self.left, &mut self.right],
                    };
                    let kinds: &[Kind] = match prelude {
                        _ if prelude.ends_with(":first") => &[Kind::First],
                        _ if prelude.ends_with(":blank") => &[Kind::Blank],
                        _ => &[Kind::Plain, Kind::First, Kind::Blank],
                    };
                    for side in sides {
                        for &kind in kinds {
                            let boxes = side.of_mut(kind);
                            boxes.retain(|b| (b.top, b.align) != position);
                            boxes.push(margin_box.clone());
                        }
                    }
                }
                _ => warnings.push(format!(
                    "@{name}: unsupported declaration {}: {}",
                    d.name(),
                    d.value()
                )),
            }
        }
    }

    /// The margin boxes of a right page or a left one of `kind`.
    fn boxes(&self, right: bool, kind: Kind) -> &[MarginBox] {
        match right {
            true => self.right.of(kind),
            false => self.left.of(kind),
        }
    }

    /// The margin box the body's last line shares its row with, on a right page or a
    /// left one of `kind`: with no bottom margin, `@bottom-right`, if no other bottom
    /// box has content.
    fn shared(&self, right: bool, kind: Kind) -> Option<&MarginBox> {
        if self.margin_bottom > 0 {
            return None;
        }
        let boxes = self.boxes(right, kind);
        let mut bottom = boxes.iter().filter(|b| !b.top && !b.content.is_empty());
        match (bottom.next(), bottom.next()) {
            (Some(b), None) if b.align == Align::Right => Some(b),
            _ => None,
        }
    }

    fn body_height(&self) -> usize {
        self.height
            .saturating_sub(self.margin_top + self.margin_bottom)
            .max(1)
    }
}

/// The items of a margin box's `content`; `None` if it has anything else.
fn content(value: &str) -> Option<Vec<Item>> {
    use cssparser::{ParseError, Token};
    if value.trim().eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let mut input = cssparser::Parser::new(value);
    let mut items = Vec::new();
    while let Ok(token) = input.next() {
        let function = match token {
            Token::QuotedString(s) => {
                items.push(Item::String(s.to_string()));
                continue;
            }
            Token::Function(name) => name.to_ascii_lowercase(),
            _ => return None,
        };
        let item = input.parse_nested_block(|input| -> Result<Item, ParseError<()>> {
            let name = input.expect_ident()?.to_string();
            let item = match function.as_str() {
                "counter" if name == "page" => Item::PageNumber,
                "counter" if name == "volume" => Item::Volume,
                "counter" if name == "volumes" => Item::Volumes,
                "string" => {
                    let policy = match input.try_parse(|input| input.expect_comma()) {
                        Err(_) => Policy::First,
                        Ok(()) => match input.expect_ident()?.to_ascii_lowercase().as_str() {
                            "first" | "page-first" => Policy::First,
                            "start" | "page-start" => Policy::Start,
                            "last" | "page-last" => Policy::Last,
                            "start-except-last" | "page-start-except-last" => {
                                Policy::StartExceptLast
                            }
                            "last-except-start" | "page-last-except-start" => {
                                Policy::LastExceptStart
                            }
                            "first-except" => Policy::FirstExcept,
                            _ => return Err(ParseError::custom(())),
                        },
                    };
                    Item::Named(name, policy)
                }
                _ => return Err(ParseError::custom(())),
            };
            input.expect_exhausted()?;
            Ok(item)
        });
        items.push(item.ok()?);
    }
    Some(items)
}

/// A page's body lines, the named strings set on it with the line they are set on,
/// the ids of the targets on it, the elements in named flows that would be on it, its
/// rows that end inside a cut word, and, in the lines the page is cut from: the line on
/// its last row if they fill it before the page ends earlier for a line it may not
/// end after, where the next page starts, and the forced page break before that one.
struct Body {
    lines: Vec<String>,
    strings: Vec<(usize, String, String)>,
    targets: Vec<String>,
    in_flow: Vec<NodeId>,
    /// The rows that end inside a word that is cut.
    cuts: Vec<usize>,
    /// Whether a volume may start with the page.
    volume: VolumeBreak,
    last_row: Option<usize>,
    next: usize,
    page_break: Option<PageBreak>,
}

/// The body of the page whose lines start at `start`, at most `height` of them.
fn body(lines: &[Line], start: usize, forced: bool, height: usize) -> Body {
    let text = |i: usize| match &lines[i] {
        Line::Text {
            cells, marks, keep, ..
        } => Some((cells.as_str(), marks, *keep)),
        Line::PageBreak(_) => None,
    };
    let blank = |i: usize| text(i).is_some_and(|(text, ..)| text.is_empty());
    let skip = match forced {
        true => 0,
        false => (start..lines.len()).take_while(|&i| blank(i)).count(),
    };
    let first = start + skip;
    // Of its first line, and of the blank lines dropped before it.
    let volume = (start..=first)
        .filter_map(|i| match lines.get(i) {
            Some(Line::Text { volume, .. }) => Some(*volume),
            _ => None,
        })
        .fold(VolumeBreak::Auto, VolumeBreak::and);
    let end = first
        + (first..lines.len())
            .take_while(|&i| text(i).is_some())
            .take(height)
            .count();
    let last_row = (end - first == height).then(|| end - 1);
    // Full, with more lines to come: end after the last line a page may end after.
    let full = end - first == height && end < lines.len() && text(end).is_some();
    let may_end = |e: usize| text(e - 1).is_some_and(|(_, _, keep)| !keep);
    let end = match full {
        true => (first + 1..=end).rev().find(|&e| may_end(e)).unwrap_or(end),
        false => end,
    };
    // The marks of dropped blank lines go to the first line.
    let marks = (start..end)
        .filter_map(|i| text(i).map(|(_, marks, _)| (i.saturating_sub(first), marks)))
        .flat_map(|(row, marks)| marks.iter().map(move |mark| (row, mark)));
    let strings = marks
        .clone()
        .filter_map(|(row, mark)| match mark {
            Mark::String(name, value) => Some((row, name.clone(), value.clone())),
            _ => None,
        })
        .collect();
    let targets = marks
        .clone()
        .filter_map(|(_, mark)| match mark {
            Mark::Target(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    let in_flow = marks
        .clone()
        .filter_map(|(_, mark)| match mark {
            Mark::InFlow(element) => Some(*element),
            _ => None,
        })
        .collect();
    let cuts = marks
        .filter_map(|(row, mark)| matches!(mark, Mark::Cut).then_some(row))
        .collect();
    let (next, page_break) = match lines.get(end) {
        Some(Line::PageBreak(page_break)) => (end + 1, Some(*page_break)),
        _ => (end, None),
    };
    Body {
        lines: (first..end)
            .filter_map(text)
            .map(|(text, ..)| text.to_string())
            .collect(),
        strings,
        targets,
        in_flow,
        cuts,
        volume,
        last_row,
        next,
        page_break,
    }
}

/// `cut`, the body of the page whose lines start at `start`, with its last row ending
/// before cell `limit`, as it shares the row with a margin box. A line there that
/// does not fit is broken again, shorter, with the rest of its run, if the page may
/// then end after it, and `lines` keeps the new lines; otherwise a full page ends a
/// line earlier.
fn fit_last_row(
    lines: &mut Vec<Line>,
    cut: Body,
    start: usize,
    forced: bool,
    height: usize,
    limit: usize,
) -> Body {
    let Some(last) = cut.last_row else {
        return cut;
    };
    if matches!(&lines[last], Line::Text { cells, .. } if cells.chars().count() <= limit) {
        return cut;
    }
    if let Some((new, count)) = rebreak(&lines[last..], limit) {
        let n = new.len();
        let old: Vec<Line> = lines.splice(last..last + count, new).collect();
        let again = body(lines, start, forced, height);
        if again.lines.len() == height {
            return again;
        }
        lines.splice(last..last + n, old);
    }
    match cut.lines.len() == height && height > 1 {
        true => body(lines, start, forced, height - 1),
        false => cut,
    }
}

/// The book typeset into volumes of pages, with the warnings: translated, laid out and
/// paginated until the pages of the targets settle, then split into volumes, each
/// after its front matter. Pages are double-sided if `duplex`.
pub fn typeset(
    document: &Document,
    styles: &Styles,
    stylesheet: &Stylesheet,
    translator: &Translator,
    duplex: bool,
) -> (Vec<Volume>, Vec<String>) {
    // The page an element names, double-sided or not, and its width.
    let page_of = |name: Option<&str>| stylesheet.page_named(name).clone().with_duplex(duplex);
    let width = |name: Option<&str>| stylesheet.page_named(name).width();
    let block = Block::build(document, styles);
    let hyphen: Vec<char> = translator.translate("-").chars().collect();
    let pass = |facts: &Facts| {
        let (braille, warnings) =
            translate(
                document,
                &block,
                styles,
                translator,
                &|reference| match reference {
                    Reference::Page(id) => facts.pages.get(id).copied(),
                    Reference::Volume | Reference::Volumes => None,
                },
            );
        let lines = flow(&braille, styles, &width, &hyphen);
        // The volumes are not known yet, nor so their first pages.
        let (_, starts, found, _) = paginate(
            &lines,
            &page_of,
            |text| translator.translate(text),
            &|_| None,
            &|_| false,
            false,
        );
        ((braille, starts), found, warnings)
    };
    let mut warnings: Vec<String> = styles
        .missing_targets()
        .iter()
        .map(|id| format!("reference: no element with id {id}"))
        .collect();
    // Each pass lays out with the facts of the one before, the first with none.
    let passes = std::iter::successors(
        Some((Facts::default(), pass(&Facts::default()))),
        |(facts, (_, found, _))| (found != facts).then(|| (found.clone(), pass(found))),
    )
    .take(PASSES);
    let last = passes.last().expect("one pass");
    let (facts, ((braille, starts), found, translation_warnings)) = last;
    warnings.extend(translation_warnings);
    if found != facts {
        warnings.push(format!(
            "page references did not settle after {PASSES} layouts"
        ));
    }

    let volumes = stylesheet.volumes();
    let ranges = volumes.split(&starts, duplex);
    // The book's pages, with the volume of each.
    let volume_of = |i: usize| {
        let k = ranges.iter().position(|range| range.contains(&i))?;
        Some((k + 1, ranges.len()))
    };
    // An area of a volume: its flows, each starting a page, on the area's page unless
    // an element names another; the first page of `@begin` is the first of the volume.
    let area = |k: usize, area: &Area, begin: bool| {
        let range = &ranges[k];
        let on = |page: Option<&usize>| page.is_some_and(|page| range.contains(&(page - 1)));
        let in_volume = |id: &str| on(found.pages.get(id));
        let number = |reference: &Reference| match reference {
            Reference::Page(id) => found.pages.get(id).copied(),
            Reference::Volume => Some(k + 1),
            Reference::Volumes => Some(ranges.len()),
        };
        let page_of = |name: Option<&str>| page_of(name.or(area.page()));
        let width = |name: Option<&str>| width(name.or(area.page()));
        let flows = area.flows().iter().map(|flow| {
            // `flow(name, volume)`: the elements that would be in the volume
            let include = |element: NodeId| !flow.volume || on(found.in_flow.get(&element));
            let block = Block::build_flow(document, styles, &flow.name, &include, &in_volume);
            translate(document, &block, styles, translator, &number)
        });
        let (blocks, warnings): (Vec<_>, Vec<Vec<String>>) = flows.unzip();
        let lines: Vec<Vec<Line>> = blocks
            .iter()
            .map(|braille| flow(braille, styles, &width, &hyphen))
            .collect();
        let lines = lines.join(&Line::PageBreak(PageBreak::Always));
        let volume = |_| Some((k + 1, ranges.len()));
        let first = |i| begin && i == 0;
        let (pages, _, _, cuts) = paginate(
            &lines,
            &page_of,
            |text| translator.translate(text),
            &volume,
            &first,
            begin,
        );
        (pages, warnings.concat(), cuts)
    };
    // Each volume's front and back matter; double-sided, the front matter ends with a
    // blank page if need be, so that the book's pages go on starting on a right page.
    let areas: Vec<_> = (0..ranges.len())
        .map(|k| {
            let count = ranges.len();
            let (front, front_warnings, front_cuts) = area(k, &volumes.begin(k, count), true);
            let (back, back_warnings, back_cuts) = area(k, &volumes.end(k, count), false);
            for warning in front_warnings.into_iter().chain(back_warnings) {
                if !warnings.contains(&warning) {
                    warnings.push(warning);
                }
            }
            (front, back, front_cuts, back_cuts)
        })
        .collect();
    // A page of the book is the first of its volume if the volume has no front matter.
    let first = |i: usize| {
        let mut starts = ranges.iter().zip(&areas);
        starts.any(|(range, (front, ..))| range.start == i && front.is_empty())
    };
    let lines = flow(&braille, styles, &width, &hyphen);
    let (pages, _, _, body_cuts) = paginate(
        &lines,
        &page_of,
        |text| translator.translate(text),
        &volume_of,
        &first,
        false,
    );
    // Each cut, as its volume and its page in the volume, both from 1, and its row.
    let mut cuts: Vec<(usize, usize, usize)> = body_cuts
        .into_iter()
        .filter_map(|cut| {
            let k = ranges.iter().position(|range| range.contains(&cut.page))?;
            let page = areas[k].0.len() + cut.page - ranges[k].start + 1;
            Some((k + 1, page, cut.row))
        })
        .collect();
    for (k, (front, _, front_cuts, back_cuts)) in areas.iter().enumerate() {
        let before_back = front.len() + ranges[k].len();
        cuts.extend(front_cuts.iter().map(|cut| (k + 1, cut.page + 1, cut.row)));
        let back = back_cuts
            .iter()
            .map(|cut| (k + 1, before_back + cut.page + 1, cut.row));
        cuts.extend(back);
    }
    cuts.sort();
    warnings.extend(cuts.into_iter().map(|(volume, page, row)| {
        format!("volume {volume}, page {page}, line {row}: a word longer than the line is cut")
    }));
    let volumes = areas
        .into_iter()
        .enumerate()
        .map(|(k, (front, back, ..))| {
            front
                .into_iter()
                .chain(pages[ranges[k].clone()].iter().cloned())
                .chain(back)
                .collect()
        })
        .collect();
    (volumes, warnings)
}

/// The document laid out as one stream of lines of `cells_per_line` cells, for a
/// braille display or notetaker, with the warnings: the flows of `@begin` of the one
/// volume, the body, then the flows of `@end`. Without pages, `@page` and page and
/// volume breaks have no effect, as CSS has it for continuous media, and a page
/// reference is left out, with a warning.
pub fn continuous(
    document: &Document,
    styles: &Styles,
    stylesheet: &Stylesheet,
    translator: &Translator,
    cells_per_line: usize,
) -> (Vec<String>, Vec<String>) {
    let width = |_: Option<&str>| cells_per_line;
    let hyphen: Vec<char> = translator.translate("-").chars().collect();
    let number = |reference: &Reference| match reference {
        Reference::Page(_) => None,
        Reference::Volume | Reference::Volumes => Some(1),
    };
    let volumes = stylesheet.volumes();
    // An area's flows, of all elements, since all are in the one volume.
    let flows = |area: Area| -> Vec<Block> {
        let all = |_| true;
        let in_volume = |_: &str| true;
        let flows = area.flows().iter();
        flows
            .map(|flow| Block::build_flow(document, styles, &flow.name, &all, &in_volume))
            .collect()
    };
    let blocks: Vec<Block> = flows(volumes.begin(0, 1))
        .into_iter()
        .chain([Block::build(document, styles)])
        .chain(flows(volumes.end(0, 1)))
        .collect();
    // The targets of the page references, which translation leaves out.
    let unnumbered: BTreeSet<&str> = blocks
        .iter()
        .flat_map(Block::runs)
        .flatten()
        .filter_map(|inline| match inline {
            Inline::Reference(_, Reference::Page(id), _) => Some(id.as_str()),
            _ => None,
        })
        .collect();
    let mut warnings: Vec<String> = styles
        .missing_targets()
        .iter()
        .map(|id| format!("reference: no element with id {id}"))
        .collect();
    let mut lines = Vec::new();
    for block in &blocks {
        let (braille, translation_warnings) =
            translate(document, block, styles, translator, &number);
        for warning in translation_warnings {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        for line in flow(&braille, styles, &width, &hyphen) {
            if let Line::Text { cells, marks, .. } = line {
                if marks.iter().any(|mark| matches!(mark, Mark::Cut)) {
                    let row = lines.len() + 1;
                    warnings.push(format!("line {row}: a word longer than the line is cut"));
                }
                lines.push(cells);
            }
        }
    }
    warnings.extend(unnumbered.into_iter().map(|id| {
        format!("target-counter() of #{id}: a continuous layout has no pages, left out")
    }));
    (lines, warnings)
}

/// The text of `margin_box` on page `i`, counted from 0, with `body` on it, the named
/// strings having the values `entry` gives when the page starts, translated by
/// `translate`, and the volume of the page and the count of volumes as `volume` says.
fn box_text(
    margin_box: &MarginBox,
    i: usize,
    body: &Body,
    entry: &BTreeMap<String, String>,
    translate: &dyn Fn(&str) -> String,
    volume: &dyn Fn(usize) -> Option<(usize, usize)>,
) -> String {
    let named = |name: &str, policy: Policy| -> &str {
        let set: Vec<_> = body.strings.iter().filter(|s| s.1 == name).collect();
        let entry = entry.get(name).map_or("", String::as_str);
        // the assignment `start` takes if the page starts with one, and those after it
        let (start, after) = match set.split_first() {
            Some((first, rest)) if first.0 == 0 => (Some(first), rest),
            _ => (None, &set[..]),
        };
        match policy {
            Policy::First => set.first().map_or(entry, |s| &s.2),
            Policy::Start => start.map_or(entry, |s| &s.2),
            Policy::Last => set.last().map_or(entry, |s| &s.2),
            Policy::StartExceptLast if after.is_empty() => "",
            Policy::StartExceptLast => start.map_or(entry, |s| &s.2),
            Policy::LastExceptStart => after.last().map_or("", |s| &s.2),
            Policy::FirstExcept if set.is_empty() => entry,
            Policy::FirstExcept => "",
        }
    };
    let text: String = margin_box
        .content
        .iter()
        .map(|item| match item {
            Item::String(s) => s.clone(),
            Item::PageNumber => (i + 1).to_string(),
            Item::Volume => volume(i).map_or(String::new(), |(k, _)| k.to_string()),
            Item::Volumes => volume(i).map_or(String::new(), |(_, n)| n.to_string()),
            Item::Named(name, policy) => named(name, *policy).to_string(),
        })
        .collect();
    if text.is_empty() {
        text
    } else {
        translate(&text)
    }
}

/// The lines cut into pages of `page.height` lines each, with the margin boxes, their
/// text translated by `translate` and the volume of each page and the count of volumes
/// as `volume` says, the first page of a volume as `first` says, how each starts, the
/// page each target is on, and the lines that end inside a word that is cut.
/// Double-sided, `even`
/// adds a blank page at the end if they are odd, so that what follows starts on a
/// right page.
///
/// A body line that shares its row with a margin box and does not fit beside it is
/// broken again, shorter, with the rest of its run; if it cannot be, or the page may
/// then not end after it, it is carried to the next page.
pub fn paginate(
    lines: &[Line],
    page_of: &dyn Fn(Option<&str>) -> Page,
    translate: impl Fn(&str) -> String,
    volume: &dyn Fn(usize) -> Option<(usize, usize)>,
    first: &dyn Fn(usize) -> bool,
    even: bool,
) -> (Vec<Vec<String>>, Vec<Start>, Facts, Vec<Cut>) {
    let kind = |i: usize| if first(i) { Kind::First } else { Kind::Plain };
    let duplex = page_of(None).duplex;
    // Odd pages are right pages, even ones left pages, single-sided all are right ones.
    let right = |number: usize| !duplex || number % 2 == 1;
    let mut lines = lines.to_vec();
    // The pages, `None` for a blank one, each body after a blank page if it must start
    // on the other side, with how it starts, its named page, and the value of each
    // named string when it starts.
    let mut pages: Vec<(Option<Body>, Start, Page)> = Vec::new();
    let mut entries: Vec<BTreeMap<String, String>> = Vec::new();
    let mut entry = BTreeMap::new();
    let (mut start, mut page_break) = (0, None);
    loop {
        // The named page of its first line: a change of page breaks the page before.
        let name = lines[start..].iter().find_map(|line| match line {
            Line::Text { page, .. } => Some(page.clone()),
            Line::PageBreak(_) => None,
        });
        let page = page_of(name.flatten().as_deref());
        let height = page.body_height();
        let forced = start == 0 || page_break.is_some();
        let mut cut = body(&lines, start, forced, height);
        let empty = cut.lines.is_empty();
        let blank = !empty
            && match page_break {
                Some(PageBreak::Right) => !right(pages.len() + 1),
                Some(PageBreak::Left) => right(pages.len() + 1) && duplex,
                _ => false,
            };
        let i = pages.len() + usize::from(blank);
        if !empty && let Some(shared) = page.shared(right(i + 1), kind(i)) {
            let cells = box_text(shared, i, &cut, &entry, &translate, volume)
                .chars()
                .count();
            let limit = page.width.saturating_sub(cells);
            cut = fit_last_row(&mut lines, cut, start, forced, height, limit);
        }
        let next = (cut.next, cut.page_break);
        // A blank page is of the named page that follows it.
        if blank {
            pages.push((None, Start::default(), page.clone()));
            entries.push(entry.clone());
        }
        if !empty {
            entries.push(entry.clone());
            entry.extend(cut.strings.iter().map(|(_, n, v)| (n.clone(), v.clone())));
            let how = Start {
                forced: page_break.is_some(),
                volume: cut.volume,
            };
            pages.push((Some(cut), how, page));
        }
        if next.0 >= lines.len() {
            break;
        }
        (start, page_break) = next;
    }
    if even && duplex && pages.len() % 2 == 1 {
        let page = pages.last().map_or_else(|| page_of(None), |p| p.2.clone());
        pages.push((None, Start::default(), page));
        entries.push(entry.clone());
    }
    let starts: Vec<Start> = pages.iter().map(|p| p.1).collect();
    let (pages, named): (Vec<Option<Body>>, Vec<Page>) = pages
        .into_iter()
        .map(|(body, _, page)| (body, page))
        .unzip();

    let mut facts = Facts::default();
    for (i, body) in pages.iter().enumerate() {
        if let Some(body) = body {
            for id in &body.targets {
                facts.pages.entry(id.to_string()).or_insert(i + 1);
            }
            for element in &body.in_flow {
                facts.in_flow.entry(*element).or_insert(i + 1);
            }
        }
    }
    let cuts = pages
        .iter()
        .zip(&named)
        .enumerate()
        .flat_map(|(i, (body, page))| {
            let rows = body.iter().flat_map(|body| body.cuts.iter());
            rows.map(move |row| Cut {
                page: i,
                row: page.margin_top + row + 1,
            })
        })
        .collect();

    let pages = pages
        .iter()
        .zip(entries)
        .zip(&named)
        .enumerate()
        .map(|(i, ((body, entry), page))| {
            // A blank page has the margin boxes of `:blank`, with an empty body.
            let empty = Body {
                lines: Vec::new(),
                strings: Vec::new(),
                targets: Vec::new(),
                in_flow: Vec::new(),
                cuts: Vec::new(),
                volume: VolumeBreak::Auto,
                last_row: None,
                next: 0,
                page_break: None,
            };
            let (body, kind) = match body {
                Some(body) => (body, kind(i)),
                None => (&empty, Kind::Blank),
            };
            let boxes = page.boxes(right(i + 1), kind);
            let text = |margin_box: &MarginBox| {
                let text = box_text(margin_box, i, body, &entry, &translate, volume);
                place(&text, margin_box.align, page.width)
            };
            // Later boxes are drawn over earlier ones.
            let margin_line = |top: bool| -> String {
                let boxes = boxes.iter().filter(|b| b.top == top);
                boxes.fold(String::new(), |line, margin_box| {
                    draw(&line, &text(margin_box))
                })
            };
            let top = (0..page.margin_top).map(|row| match row {
                0 => margin_line(true),
                _ => String::new(),
            });
            let bottom = (0..page.margin_bottom).map(|row| match row + 1 == page.margin_bottom {
                true => margin_line(false),
                false => String::new(),
            });
            let padding = page.body_height() - body.lines.len();
            let mut rows: Vec<String> = top
                .chain(body.lines.iter().cloned())
                .chain(std::iter::repeat_n(String::new(), padding))
                .chain(bottom)
                .collect();
            if let Some(shared) = page.shared(right(i + 1), kind) {
                let row = page.margin_top + page.body_height() - 1;
                rows[row] = draw(&rows[row], &text(shared));
            }
            rows
        })
        .collect();
    (pages, starts, facts, cuts)
}

/// `over` drawn over `under`, cell by cell, its blanks excepted, without blanks at
/// the end.
fn draw(under: &str, over: &str) -> String {
    let mut cells: Vec<char> = under.chars().collect();
    let over: Vec<char> = over.chars().collect();
    cells.resize(cells.len().max(over.len()), BLANK);
    for (cell, c) in cells.iter_mut().zip(over) {
        if c != BLANK {
            *cell = c;
        }
    }
    let text: String = cells.into_iter().collect();
    text.trim_end_matches(BLANK).to_string()
}

fn place(cells: &str, align: Align, width: usize) -> String {
    let free = width.saturating_sub(cells.chars().count());
    let pad = match align {
        Align::Left => 0,
        Align::Center => free / 2,
        Align::Right => free,
    };
    std::iter::repeat_n(BLANK, pad)
        .chain(cells.chars())
        .collect()
}

/// Whether a page selector is supported: a name or none, then `:left`, `:right` or
/// nothing.
fn supported(prelude: &str) -> bool {
    let name = [":left", ":right", ":first", ":blank"]
        .iter()
        .find_map(|pseudo| prelude.strip_suffix(pseudo))
        .unwrap_or(prelude);
    !name.contains(':')
}

/// The pages, each line as it is, pages separated by a form feed and volumes by two.
pub fn dump(volumes: &[Volume]) -> String {
    let volumes: Vec<String> = volumes
        .iter()
        .map(|pages| {
            let pages: Vec<String> = pages.iter().map(|page| page.join("\n") + "\n").collect();
            pages.join("\u{c}")
        })
        .collect();
    volumes.join("\u{c}\u{c}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::Layout;
    use crate::fixtures;
    use louis::{Direction, Translator};

    /// Each page after a `--- page` line, in braille ASCII
    /// with each line ending in `|`. Each fixture also holds `table.utb`.
    #[test]
    fn fixtures() {
        fixtures::run("tests/page", |dir, document, styles, settings| {
            let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
            let (stylesheet, _) = Stylesheet::parse(
                &read("style.css"),
                std::path::Path::new("style.css"),
                settings.layout,
                &mut fixtures::load(dir),
            );
            let translator =
                Translator::from_table_source(&read("table.utb"), Direction::Forward).unwrap();
            let show = |warnings: Vec<String>| -> String {
                warnings.iter().map(|w| format!("warning: {w}\n")).collect()
            };
            if settings.layout == Layout::Continuous {
                let cells_per_line = settings.cells_per_line.unwrap_or(40).into();
                let (lines, warnings) =
                    continuous(document, styles, &stylesheet, &translator, cells_per_line);
                let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
                return show(warnings) + &fixtures::ascii(&lines);
            }
            let (volumes, warnings) =
                typeset(document, styles, &stylesheet, &translator, settings.duplex);
            let warnings = show(warnings);
            // Volumes are shown only if there is more than one.
            let volume = |k: usize| match volumes.len() {
                1 => String::new(),
                _ => format!("=== volume {}\n", k + 1),
            };
            let pages: String = volumes
                .iter()
                .enumerate()
                .flat_map(|(k, pages)| {
                    let pages = pages.iter().map(|lines| {
                        let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
                        "--- page\n".to_string() + &fixtures::ascii(&lines)
                    });
                    std::iter::once(volume(k)).chain(pages)
                })
                .collect();
            warnings + &pages
        });
    }
}
