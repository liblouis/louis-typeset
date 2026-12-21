//! Volumes: the pages of the book split into volumes, by the `@volume` rule.
//!
//! `@volume` supports `max-length` and `min-length`, in pages, as in Pipeline's braille
//! CSS. Without `max-length` the book is one volume, unless it has forced volume
//! breaks. Otherwise it gets the fewest volumes of at most `max-length` pages each,
//! and of at least `min-length` if they can all have that many. A volume starts at
//! every page with `volume-break-before` or `-after: always` before it. Of the ways to
//! split it so, the one chosen starts its volumes where it costs least: where a break
//! is preferred (`prefer`), then after a forced page break, then elsewhere, such as
//! the middle of a chapter, and only if nothing else will do where one is avoided
//! (`avoid`, or inside a block with `volume-break-inside: avoid`); then it has the
//! most even volumes.
//!
//! Double-sided, a volume starts on a right page, an odd one.
//!
//! Pages are numbered through the book, so a volume split does not move a page
//! reference.
//!
//! `@begin` and `@end` in `@volume` give each volume's front and back matter:
//! `content: flow(name) ...`, the named flows in order, laid out for that volume on
//! pages of their own, by the `@page` rules named by `page: <name>`, if given. Their
//! pages are numbered from 1 in each volume, each area by itself, and are not counted
//! in `max-length`. Double-sided, a blank page follows an odd number of front matter
//! pages, with the margin boxes of `@page :blank`. `flow(name)` and `flow(name,
//! document)` hold all the elements of the flow, `flow(name, volume)` only those that
//! would be in the volume, where they are in the book.
//!
//! `@volume:first` applies to the first volume, over `@volume`: its lengths and its
//! areas, for a title page or a full contents list in the first volume only.
//! `@volume:last` applies to the last volume in the same way, and `@volume:nth(<n>)`
//! to the nth. A volume can match several, such as the one volume of a book in one,
//! the later rule winning, as in CSS. The split tries the fewest volumes
//! first, so for each number of volumes it knows which one is last.

use std::ops::Range;

use crate::css::{Declaration, PageRule};
use crate::style::VolumeBreak;

/// How a page of the book starts: whether after a forced page break, and whether a
/// volume may start with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Start {
    pub forced: bool,
    pub volume: VolumeBreak,
}

/// The `@volume` rules, from which each volume's settings follow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Volumes {
    rules: Vec<Rule>,
    /// The names of the pages of all areas.
    page_names: Vec<String>,
}

/// A supported `@volume` rule: which volumes it is for, its declarations and its
/// at-rules, `@begin` and `@end`, each by name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    selector: Selector,
    declarations: Vec<Declaration>,
    at_rules: Vec<(String, Vec<Declaration>)>,
}

/// The volumes a rule is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Selector {
    All,
    First,
    Last,
    /// The nth volume, from 1.
    Nth(usize),
}

impl Selector {
    /// `prelude`'s selector, `None` if it is not supported.
    fn parse(prelude: &str) -> Option<Selector> {
        let prelude: String = prelude.split_whitespace().collect();
        Some(match prelude.as_str() {
            "" => Selector::All,
            ":first" => Selector::First,
            ":last" => Selector::Last,
            nth => Selector::Nth(
                nth.strip_prefix(":nth(")?
                    .strip_suffix(')')?
                    .parse()
                    .ok()
                    .filter(|&n| n > 0)?,
            ),
        })
    }

    /// Whether it is for volume `k` of `count`, from 0.
    fn matches(self, k: usize, count: usize) -> bool {
        match self {
            Selector::All => true,
            Selector::First => k == 0,
            Selector::Last => k + 1 == count,
            Selector::Nth(n) => k + 1 == n,
        }
    }
}

/// What `@volume` rules say about a volume.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Settings {
    max_length: Option<usize>,
    min_length: usize,
    /// The front matter and the back matter.
    begin: Area,
    end: Area,
}

/// An area of a volume, `@begin` or `@end`: the named flows it holds, and the name of
/// its pages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Area {
    flows: Vec<Flow>,
    page: Option<String>,
}

/// A named flow an area holds, `flow(name)` or `flow(name, document)`, all its
/// elements, or `flow(name, volume)`, those added within the volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub name: String,
    pub volume: bool,
}

impl Area {
    /// The named flows, in order.
    pub fn flows(&self) -> &[Flow] {
        &self.flows
    }

    /// The name of the area's pages, if they are named.
    pub fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }
}

impl Settings {
    /// These settings with the declarations of `rule`, with a warning for each one not
    /// supported.
    fn read(mut self, rule: &Rule, warnings: &mut Vec<String>) -> Settings {
        for d in &rule.declarations {
            let pages = d.value().parse::<usize>().ok().filter(|&n| n > 0);
            match (d.name(), pages) {
                ("max-length", Some(n)) => self.max_length = Some(n),
                ("min-length", Some(n)) => self.min_length = n,
                _ => warnings.push(format!(
                    "@volume: unsupported declaration {}: {}",
                    d.name(),
                    d.value()
                )),
            }
        }
        for (name, declarations) in &rule.at_rules {
            let area = match name.as_str() {
                "begin" => &mut self.begin,
                "end" => &mut self.end,
                _ => {
                    warnings.push(format!("@volume: @{name} is not supported"));
                    continue;
                }
            };
            for d in declarations {
                match (d.name(), flows(d.value()), d.value().trim()) {
                    ("content", Some(flows), _) => area.flows = flows,
                    ("page", _, "auto") => area.page = None,
                    ("page", _, page) if !page.contains(char::is_whitespace) => {
                        area.page = Some(page.to_string())
                    }
                    _ => warnings.push(format!(
                        "@{name}: unsupported declaration {}: {}",
                        d.name(),
                        d.value()
                    )),
                }
            }
        }
        self
    }
}

impl Volumes {
    /// The volume settings the `@volume` rules give, with a warning for everything not
    /// supported.
    pub fn from_rules(rules: &[PageRule]) -> (Volumes, Vec<String>) {
        let mut warnings = Vec::new();
        let mut supported = Vec::new();
        for rule in rules.iter().filter(|rule| rule.name() == "volume") {
            let Some(selector) = Selector::parse(rule.prelude()) else {
                warnings.push(format!(
                    "@volume {}: volume selectors other than :first, :last and :nth() are not supported",
                    rule.prelude().trim()
                ));
                continue;
            };
            supported.push(Rule {
                selector,
                declarations: rule.declarations().to_vec(),
                at_rules: rule.at_rules().to_vec(),
            });
        }
        // Each rule by itself, for its warnings and the names of its pages.
        let mut page_names = Vec::new();
        for rule in &supported {
            let settings = Settings::default().read(rule, &mut warnings);
            let names = [settings.begin.page, settings.end.page];
            page_names.extend(names.into_iter().flatten());
        }
        let volumes = Volumes {
            rules: supported,
            page_names,
        };
        (volumes, warnings)
    }

    /// The settings of volume `k` of `count`, from 0: those of the rules for all
    /// volumes, then those of the rules with a selector for it, in order, later
    /// declarations winning.
    fn settings(&self, k: usize, count: usize) -> Settings {
        let all = self.rules.iter().filter(|r| r.selector == Selector::All);
        let selected = self
            .rules
            .iter()
            .filter(|r| r.selector != Selector::All && r.selector.matches(k, count));
        // their warnings were given by `from_rules`
        let mut warnings = Vec::new();
        all.chain(selected)
            .fold(Settings::default(), |settings, rule| {
                settings.read(rule, &mut warnings)
            })
    }

    /// The front matter of volume `k` of `count`, from 0.
    pub fn begin(&self, k: usize, count: usize) -> Area {
        self.settings(k, count).begin
    }

    /// The back matter of volume `k` of `count`, from 0.
    pub fn end(&self, k: usize, count: usize) -> Area {
        self.settings(k, count).end
    }

    /// The names of the pages of all areas.
    pub fn page_names(&self) -> impl Iterator<Item = &str> {
        self.page_names.iter().map(String::as_str)
    }

    /// The pages of each volume, for a book whose pages start as `starts` says, with
    /// volumes starting on right pages only if `duplex`.
    pub fn split(&self, starts: &[Start], duplex: bool) -> Vec<Range<usize>> {
        let pages = starts.len();
        let one = || std::iter::once(0..pages).collect();
        let always = |page: usize| page > 0 && starts[page].volume == VolumeBreak::Always;
        if !(0..pages).any(always)
            && self
                .settings(0, 1)
                .max_length
                .is_none_or(|max| pages <= max)
        {
            return one();
        }
        // The fewest and most pages of volume `k` of `count`, from 0.
        let limits = |k: usize, count: usize, with_min: bool| {
            let settings = self.settings(k, count);
            let max = settings.max_length.unwrap_or(pages);
            let min = match with_min {
                true => settings.min_length.clamp(1, max),
                false => 1,
            };
            (min, max)
        };
        // Where a volume may start, and how much it costs to start one there: least
        // where a break is preferred, then after a forced page break, then elsewhere;
        // where a break is avoided, more than all other starts together, so only if
        // no other split will do.
        let avoided = 2 * pages + 1;
        let cost = |page: usize| match (duplex && page % 2 == 1, starts[page]) {
            (true, _) => None,
            (false, Start { volume, forced }) => Some(match volume {
                VolumeBreak::Always | VolumeBreak::Prefer => 0,
                VolumeBreak::Avoid => avoided,
                VolumeBreak::Auto if forced => 1,
                VolumeBreak::Auto => 2,
            }),
        };
        (2..=pages)
            .find_map(|count| {
                split(pages, count, |k| limits(k, count, true), cost, always)
                    .or_else(|| split(pages, count, |k| limits(k, count, false), cost, always))
            })
            .unwrap_or_else(one)
    }
}

/// The flows of `flow(name[, document | volume]) ...`, `none` for none; `None` if it
/// has anything else.
fn flows(value: &str) -> Option<Vec<Flow>> {
    use cssparser::{ParseError, Parser, Token};
    if value.trim() == "none" {
        return Some(Vec::new());
    }
    let mut input = Parser::new(value);
    let mut flows = Vec::new();
    while !input.is_exhausted() {
        match input.next().ok()? {
            Token::Function(name) if name.eq_ignore_ascii_case("flow") => {}
            _ => return None,
        }
        let flow = input
            .parse_nested_block(|input| -> Result<Flow, ParseError<()>> {
                let name = input.expect_ident()?.to_string();
                let volume = match input.try_parse(|input| input.expect_comma()) {
                    Err(_) => false,
                    Ok(()) => match input.expect_ident()?.to_ascii_lowercase().as_str() {
                        "document" => false,
                        "volume" => true,
                        _ => return Err(ParseError::custom(())),
                    },
                };
                input.expect_exhausted()?;
                Ok(Flow { name, volume })
            })
            .ok()?;
        flows.push(flow);
    }
    Some(flows)
}

/// The cheapest split of `pages` pages into `count` volumes, volume `k` (from 0) of
/// `limits(k)` pages at the fewest and most, if there is one: the least `cost` of the
/// volumes' starts together, then the most even volumes; no volume starts where `cost`
/// is `None`, and one starts at every page `always` gives.
fn split(
    pages: usize,
    count: usize,
    limits: impl Fn(usize) -> (usize, usize),
    cost: impl Fn(usize) -> Option<usize>,
    always: impl Fn(usize) -> bool,
) -> Option<Vec<Range<usize>>> {
    // forced[i]: how many pages before page `i` a volume must start with, so that a
    // volume from `start` to `end` must not hold one after its first page when
    // forced[end] > forced[start + 1].
    let forced: Vec<usize> = std::iter::once(0)
        .chain((0..pages).scan(0, |n, page| {
            *n += usize::from(always(page));
            Some(*n)
        }))
        .collect();
    // best[k][end]: the cost of the first `end` pages as `k` volumes, and where the
    // last one starts. Evenness is the squared difference of each volume's length,
    // times `count`, from the book's length.
    type Best = Option<((usize, usize), usize)>;
    let mut best: Vec<Vec<Best>> = vec![vec![None; pages + 1]; count + 1];
    best[0][0] = Some(((0, 0), 0));
    for k in 1..=count {
        let (min, max) = limits(k - 1);
        for end in 1..=pages {
            let Some(latest) = end.checked_sub(min) else {
                continue;
            };
            best[k][end] = (end.saturating_sub(max)..=latest)
                .filter(|&start| forced[end] == forced[start + 1])
                .filter_map(|start| {
                    let ((starts, uneven), _) = best[k - 1][start]?;
                    let start_cost = match start {
                        0 => 0,
                        _ => cost(start)?,
                    };
                    let deviation = ((end - start) * count).abs_diff(pages).pow(2);
                    Some(((starts + start_cost, uneven + deviation), start))
                })
                .min();
        }
    }
    best[count][pages]?;
    let mut volumes: Vec<Range<usize>> =
        std::iter::successors(Some((count, pages)), |&(k, end)| {
            let (_, start) = best[k][end]?;
            (k > 1).then_some((k - 1, start))
        })
        .map(|(k, end)| best[k][end].map_or(0, |(_, start)| start)..end)
        .collect();
    volumes.reverse();
    Some(volumes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::Layout;

    /// The volumes of the `@volume` rules in `css`.
    fn parse(css: &str) -> Volumes {
        let layout = Layout::Paged;
        let rules = crate::css::parse(css, std::path::Path::new(""), layout, &mut |_| {
            Err(String::new())
        })
        .1;
        let (volumes, warnings) = Volumes::from_rules(&rules);
        assert!(warnings.is_empty(), "{warnings:?}");
        volumes
    }

    fn volumes(max: usize, min: usize) -> Volumes {
        match min {
            0 => parse(&format!("@volume {{ max-length: {max} }}")),
            _ => parse(&format!(
                "@volume {{ max-length: {max}; min-length: {min} }}"
            )),
        }
    }

    /// Pages that start chapters at the given indexes, the first included.
    fn chapters(pages: usize, starts: &[usize]) -> Vec<Start> {
        let forced = |i| i == 0 || starts.contains(&i);
        (0..pages)
            .map(|i| Start {
                forced: forced(i),
                volume: VolumeBreak::Auto,
            })
            .collect()
    }

    /// `starts` with volume break `value` at the given indexes.
    fn with(mut starts: Vec<Start>, value: VolumeBreak, at: &[usize]) -> Vec<Start> {
        for &i in at {
            starts[i].volume = value;
        }
        starts
    }

    #[test]
    fn one_volume_without_max_length_or_when_it_fits() {
        assert_eq!(
            Volumes::default().split(&chapters(500, &[]), false),
            vec![0..500]
        );
        assert_eq!(volumes(10, 0).split(&chapters(10, &[]), false), vec![0..10]);
    }

    #[test]
    fn even_volumes_without_chapters() {
        assert_eq!(
            volumes(10, 0).split(&chapters(21, &[]), false),
            vec![0..7, 7..14, 14..21]
        );
    }

    #[test]
    fn chapter_starts_before_evenness() {
        // 0..12 and 12..20 would be more even; 9 starts a chapter
        assert_eq!(
            volumes(12, 0).split(&chapters(20, &[9]), false),
            vec![0..9, 9..20]
        );
    }

    #[test]
    fn min_length_and_max_length() {
        // a chapter at 3 is too early for min-length 5, at 15 too late for max-length 12
        assert_eq!(
            volumes(12, 5).split(&chapters(20, &[3, 15]), false),
            vec![0..10, 10..20]
        );
        // min-length is dropped when the volumes cannot all have it
        assert_eq!(
            volumes(12, 15).split(&chapters(20, &[9]), false),
            vec![0..9, 9..20]
        );
    }

    #[test]
    fn first_volume_lengths() {
        let volumes = parse("@volume { max-length: 10 } @volume:first { max-length: 4 }");
        // a first volume of 4 pages at most, the others of 10
        assert_eq!(
            volumes.split(&chapters(20, &[]), false),
            vec![0..4, 4..12, 12..20]
        );
    }

    #[test]
    fn last_volume_lengths() {
        let volumes = parse("@volume { max-length: 10 } @volume:last { max-length: 4 }");
        // a last volume of 4 pages at most, the others of 10
        assert_eq!(
            volumes.split(&chapters(20, &[]), false),
            vec![0..8, 8..16, 16..20]
        );
        // a book of one volume is in its last volume too
        assert_eq!(volumes.split(&chapters(4, &[]), false), vec![0..4]);
        assert_eq!(volumes.split(&chapters(8, &[]), false), vec![0..4, 4..8]);
    }

    #[test]
    fn nth_volume_lengths() {
        let volumes = parse("@volume { max-length: 10 } @volume:nth(2) { max-length: 4 }");
        // a second volume of 4 pages at most, the others of 10
        assert_eq!(
            volumes.split(&chapters(20, &[]), false),
            vec![0..8, 8..12, 12..20]
        );
    }

    #[test]
    fn volume_breaks() {
        use VolumeBreak::*;
        // a forced volume break makes volumes even without max-length, and splits
        // around itself
        assert_eq!(
            Volumes::default().split(&with(chapters(20, &[]), Always, &[5]), false),
            vec![0..5, 5..20]
        );
        assert_eq!(
            volumes(12, 0).split(&with(chapters(20, &[]), Always, &[3]), false),
            vec![0..3, 3..11, 11..20]
        );
        // a preferred break before a chapter start, which goes before evenness
        assert_eq!(
            volumes(12, 0).split(&with(chapters(20, &[9]), Prefer, &[11]), false),
            vec![0..11, 11..20]
        );
        // an avoided break only if nothing else will do: chapters at 9 and 11, 9 avoided
        assert_eq!(
            volumes(12, 0).split(&with(chapters(20, &[9, 11]), Avoid, &[9]), false),
            vec![0..11, 11..20]
        );
        // every start avoided: as if none were
        let avoided: Vec<usize> = (1..20).collect();
        assert_eq!(
            volumes(10, 0).split(&with(chapters(20, &[]), Avoid, &avoided), false),
            vec![0..10, 10..20]
        );
    }

    #[test]
    fn double_sided_volumes_start_on_right_pages() {
        // the chapter at 9 is a left page
        assert_eq!(
            volumes(12, 0).split(&chapters(20, &[9]), true),
            vec![0..10, 10..20]
        );
        // volumes of at most 3 pages that start on right pages have 2, the last 3
        assert_eq!(
            volumes(3, 0).split(&chapters(7, &[]), true),
            vec![0..2, 2..4, 4..7]
        );
    }
}
