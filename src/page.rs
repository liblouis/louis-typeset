//! Pages: the `@page` rule, and the lines of the flow cut into pages.
//!
//! `@page` supports `size: <width> <height>` in cells and lines (40 25 if not given),
//! `margin-top` and `margin-bottom` in lines, and the margin boxes `@top-left`,
//! `@top-center`, `@top-right`, `@bottom-left`, `@bottom-center` and `@bottom-right`,
//! in the first line of the top margin or the last line of the bottom margin. Their
//! `content` is strings, `counter(page)`, `counter(volume)`, `counter(volumes)` and
//! `string(name)`, translated together, or
//! `none`. `@page :left` and `@page :right` take margin boxes for left and right pages,
//! over those of `@page`. A named page, such as `@page front` and `@page front:left`
//! for the pages `@volume`'s `@begin` or `@end` names, takes those of the rules without a name
//! and its own over them.
//!
//! Pages are double-sided if the embosser is asked to emboss both sides: then odd pages
//! are right pages and even ones left pages, and a page break to a side starts a blank
//! page first if need be. Single-sided, every page is a right page. A blank page has
//! no margin boxes, but a page number.
//!
//! `string(name)` is a named string, as in CSS GCPM, with its policy: `first` (the
//! default) is the first value set on the page, `start` the first one if it is set on
//! the page's first line, `last` the last one, and `first-except` nothing if the page
//! sets one; otherwise each is the last value set on an earlier page, or nothing.
//!
//! Typesetting lays out and paginates the book until the page each reference points
//! to is the page it was laid out with, at most `PASSES` times: a reference's number
//! can move text to another page, and with it another target.
//!
//! A page ends when its body is full or at a forced page break. A full page ends
//! earlier, at its last line a page may end after, if the line that fills it may not
//! end a page; if it has no such line, it ends full. Blank lines at the top of a page
//! are dropped after a page that ended without a forced break, and kept after one, as
//! CSS keeps margins at forced breaks only.

use crate::boxes::Block;
use crate::css::{Declaration, PageRule};
use crate::flow::{BLANK, Line, Mark, flow};
use crate::style::{PageBreak, Reference, Styles, Stylesheet};
use crate::translate::translate;
use crate::volume::Area;
use roxmltree::Document;

use louis::Translator;
use std::collections::{BTreeMap, HashMap};

/// What layout found out: the number of the page each target is on, by id.
pub type Facts = HashMap<String, usize>;

/// The pages of a volume, each its lines.
pub type Volume = Vec<Vec<String>>;

/// The most layouts of the book before typesetting gives up on settling the pages.
const PASSES: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    width: usize,
    height: usize,
    margin_top: usize,
    margin_bottom: usize,
    /// The margin boxes of left pages and of right pages.
    left: Vec<MarginBox>,
    right: Vec<MarginBox>,
    duplex: bool,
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
            left: Vec::new(),
            right: Vec::new(),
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
    /// winning, those of `:left` and `:right` over those of none, and those of the name
    /// over those without, with a warning for everything not supported.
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
            .flat_map(|name| ["", ":left", ":right"].map(|side| format!("{name}{side}")))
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
                "@page {}: page selectors other than names, :left and :right are not supported",
                rule.prelude()
            ));
        }
        let boxes = || page.left.iter().chain(&page.right);
        for (margin, side) in [(page.margin_top, true), (page.margin_bottom, false)] {
            if margin == 0 && boxes().any(|b| b.top == side) {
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
                    for boxes in sides {
                        boxes.retain(|b| (b.top, b.align) != position);
                        boxes.push(margin_box.clone());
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
                            "first" => Policy::First,
                            "start" => Policy::Start,
                            "last" => Policy::Last,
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

/// A page's body lines, the named strings set on it with the line they are set on, and
/// the ids of the targets on it.
struct Body<'l> {
    lines: Vec<&'l str>,
    strings: Vec<(usize, &'l str, &'l str)>,
    targets: Vec<&'l str>,
}

/// The body of the page whose lines start at `start`, at most `height` of them, where
/// the next page's start, and the forced page break before that one, if any.
fn body(
    lines: &[Line],
    start: usize,
    forced: bool,
    height: usize,
) -> (Body<'_>, usize, Option<PageBreak>) {
    let text = |i: usize| match &lines[i] {
        Line::Text(text, strings, keep) => Some((text.as_str(), strings, *keep)),
        Line::PageBreak(_) => None,
    };
    let blank = |i: usize| text(i).is_some_and(|(text, ..)| text.is_empty());
    let skip = match forced {
        true => 0,
        false => (start..lines.len()).take_while(|&i| blank(i)).count(),
    };
    let first = start + skip;
    let end = first
        + (first..lines.len())
            .take_while(|&i| text(i).is_some())
            .take(height)
            .count();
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
            Mark::String(name, value) => Some((row, name.as_str(), value.as_str())),
            Mark::Target(_) => None,
        })
        .collect();
    let targets = marks
        .filter_map(|(_, mark)| match mark {
            Mark::Target(id) => Some(id.as_str()),
            Mark::String(..) => None,
        })
        .collect();
    let body = Body {
        lines: (first..end)
            .filter_map(text)
            .map(|(text, ..)| text)
            .collect(),
        strings,
        targets,
    };
    match lines.get(end) {
        Some(Line::PageBreak(page_break)) => (body, end + 1, Some(*page_break)),
        _ => (body, end, None),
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
    let page = &stylesheet.page().clone().with_duplex(duplex);
    let block = Block::build(document, styles);
    let hyphen: Vec<char> = translator.translate("-").chars().collect();
    let lay_out = |block: &Block, page: &Page, number: &dyn Fn(&Reference) -> Option<usize>| {
        let (braille, warnings) = translate(block, styles, translator, number);
        let lines = flow(&braille, styles, page.width(), &hyphen);
        (lines, warnings)
    };
    let pass = |facts: &Facts| {
        let (lines, warnings) = lay_out(&block, page, &|reference| match reference {
            Reference::Page(id) => facts.get(id).copied(),
            Reference::Volume | Reference::Volumes => None,
        });
        let (_, forced, found) =
            paginate(&lines, page, |text| translator.translate(text), &|_| None);
        ((lines, forced), found, warnings)
    };
    let mut warnings: Vec<String> = styles
        .missing_targets()
        .iter()
        .map(|id| format!("target-counter: no element with id {id}"))
        .collect();
    // Each pass lays out with the facts of the one before, the first with none.
    let passes = std::iter::successors(
        Some((Facts::new(), pass(&Facts::new()))),
        |(facts, (_, found, _))| (found != facts).then(|| (found.clone(), pass(found))),
    )
    .take(PASSES);
    let last = passes.last().expect("one pass");
    let (facts, ((lines, forced), found, translation_warnings)) = last;
    warnings.extend(translation_warnings);
    if found != facts {
        warnings.push(format!(
            "page references did not settle after {PASSES} layouts"
        ));
    }

    let volumes = stylesheet.volumes();
    let ranges = volumes.split(&forced, duplex);
    // The book's pages, with the volume of each.
    let volume_of = |i: usize| {
        let k = ranges.iter().position(|range| range.contains(&i))?;
        Some((k + 1, ranges.len()))
    };
    let (pages, ..) = paginate(&lines, page, |text| translator.translate(text), &volume_of);
    // An area of a volume: its flows, each starting a page.
    let area = |k: usize, area: &Area, page: &Page| {
        let range = &ranges[k];
        let in_volume = |id: &str| {
            found
                .get(id)
                .is_some_and(|page| range.contains(&(page - 1)))
        };
        let number = |reference: &Reference| match reference {
            Reference::Page(id) => found.get(id).copied(),
            Reference::Volume => Some(k + 1),
            Reference::Volumes => Some(ranges.len()),
        };
        let page = &page.clone().with_duplex(duplex);
        let flows = area.flows().iter().map(|name| {
            let block = Block::build_flow(document, styles, name, &in_volume);
            lay_out(&block, page, &number)
        });
        let (lines, warnings): (Vec<Vec<Line>>, Vec<Vec<String>>) = flows.unzip();
        let lines = lines.join(&Line::PageBreak(PageBreak::Always));
        let volume = |_| Some((k + 1, ranges.len()));
        let (pages, ..) = paginate(&lines, page, |text| translator.translate(text), &volume);
        (pages, warnings.concat())
    };
    let volumes = (0..ranges.len())
        .map(|k| {
            let begin_page = stylesheet.page_named(volumes.begin(k).page());
            let end_page = stylesheet.page_named(volumes.end(k).page());
            let (front, front_warnings) = area(k, volumes.begin(k), begin_page);
            let (back, back_warnings) = area(k, volumes.end(k), end_page);
            for warning in front_warnings.into_iter().chain(back_warnings) {
                if !warnings.contains(&warning) {
                    warnings.push(warning);
                }
            }
            // Double-sided, the book's pages go on starting on a right page.
            let height = begin_page.height;
            let blank = (duplex && front.len() % 2 == 1).then(|| vec![String::new(); height]);
            front
                .into_iter()
                .chain(blank)
                .chain(pages[ranges[k].clone()].iter().cloned())
                .chain(back)
                .collect()
        })
        .collect();
    (volumes, warnings)
}

/// The lines cut into pages of `page.height` lines each, with the margin boxes, their
/// text translated by `translate` and the volume of each page and the count of volumes
/// as `volume` says, whether each starts after a forced page break, and the page each
/// target is on.
pub fn paginate(
    lines: &[Line],
    page: &Page,
    translate: impl Fn(&str) -> String,
    volume: &dyn Fn(usize) -> Option<(usize, usize)>,
) -> (Vec<Vec<String>>, Vec<bool>, Facts) {
    let height = page.body_height();
    // Each body with the forced page break before it.
    let first = (None, body(lines, 0, true, height));
    let bodies = std::iter::successors(Some(first), |(_, (_, next, page_break))| {
        let body = body(lines, *next, page_break.is_some(), height);
        (*next < lines.len()).then_some((*page_break, body))
    })
    .map(|(page_break, (body, ..))| (page_break, body))
    .filter(|(_, body)| !body.lines.is_empty());
    // Odd pages are right pages, even ones left pages, single-sided all are right ones.
    let right = |number: usize| !page.duplex || number % 2 == 1;
    // The pages, `None` for a blank one, each body after a blank page if it must start
    // on the other side.
    let pages: Vec<(Option<Body>, bool)> = bodies
        .scan(0, |pages, (page_break, body)| {
            let blank = match page_break {
                Some(PageBreak::Right) => !right(*pages + 1),
                Some(PageBreak::Left) => right(*pages + 1) && page.duplex,
                _ => false,
            };
            *pages += 1 + usize::from(blank);
            let blank = blank.then_some((None, false));
            Some(
                blank
                    .into_iter()
                    .chain([(Some(body), page_break.is_some())]),
            )
        })
        .flatten()
        .collect();
    let (pages, forced): (Vec<Option<Body>>, Vec<bool>) = pages.into_iter().unzip();

    let mut facts = Facts::new();
    for (i, body) in pages.iter().enumerate() {
        for id in body.iter().flat_map(|body| &body.targets) {
            facts.entry(id.to_string()).or_insert(i + 1);
        }
    }

    // The value of each named string when each page starts.
    let entries: Vec<BTreeMap<&str, &str>> = pages
        .iter()
        .scan(BTreeMap::new(), |entry, body| {
            let current = entry.clone();
            let strings = body.iter().flat_map(|body| &body.strings);
            entry.extend(strings.map(|&(_, name, value)| (name, value)));
            Some(current)
        })
        .collect();

    let pages = pages
        .iter()
        .zip(entries)
        .enumerate()
        .map(|(i, (body, entry))| {
            let Some(body) = body else {
                return vec![String::new(); page.height];
            };
            let boxes = match right(i + 1) {
                true => &page.right,
                false => &page.left,
            };
            let named = |name: &str, policy: Policy| -> &str {
                let set: Vec<_> = body.strings.iter().filter(|s| s.1 == name).collect();
                let entry = entry.get(name).copied().unwrap_or_default();
                match policy {
                    Policy::First => set.first().map_or(entry, |s| s.2),
                    Policy::Start => set.first().filter(|s| s.0 == 0).map_or(entry, |s| s.2),
                    Policy::Last => set.last().map_or(entry, |s| s.2),
                    Policy::FirstExcept if set.is_empty() => entry,
                    Policy::FirstExcept => "",
                }
            };
            let text = |margin_box: &MarginBox| -> String {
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
            };
            let margin_line = |top: bool| -> String {
                let mut cells: Vec<char> = Vec::new();
                for margin_box in boxes.iter().filter(|b| b.top == top) {
                    let placed: Vec<char> = place(&text(margin_box), margin_box.align, page.width)
                        .chars()
                        .collect();
                    // Later boxes are drawn over earlier ones, blanks excepted.
                    cells.resize(cells.len().max(placed.len()), BLANK);
                    for (cell, c) in cells.iter_mut().zip(placed) {
                        if c != BLANK {
                            *cell = c;
                        }
                    }
                }
                let text: String = cells.into_iter().collect();
                text.trim_end_matches(BLANK).to_string()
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
            top.chain(body.lines.iter().map(|line| line.to_string()))
                .chain(std::iter::repeat_n(String::new(), padding))
                .chain(bottom)
                .collect()
        })
        .collect();
    (pages, forced, facts)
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
    let name = prelude
        .strip_suffix(":left")
        .or_else(|| prelude.strip_suffix(":right"))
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
    use louis::{Direction, Translator};

    /// Each page after a `--- page` line, in braille ASCII
    /// with each line ending in `|`. Each fixture also holds `table.utb`.
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/page", |dir, document, styles| {
            let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
            let (stylesheet, _) = crate::style::Stylesheet::parse(&read("style.css"));
            // Fixtures whose name starts with `duplex` are double-sided.
            let duplex = dir
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("duplex"));
            let translator =
                Translator::from_table_source(&read("table.utb"), Direction::Forward).unwrap();
            let (volumes, warnings) = typeset(document, styles, &stylesheet, &translator, duplex);
            let warnings: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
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
                        "--- page\n".to_string() + &crate::fixtures::ascii(&lines)
                    });
                    std::iter::once(volume(k)).chain(pages)
                })
                .collect();
            warnings + &pages
        });
    }
}
