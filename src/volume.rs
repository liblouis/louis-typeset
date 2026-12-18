//! Volumes: the pages of the book split into volumes, by the `@volume` rule.
//!
//! `@volume` supports `max-length` and `min-length`, in pages, as in Pipeline's braille
//! CSS. Without `max-length` the book is one volume. Otherwise it gets the fewest
//! volumes of at most `max-length` pages each, and of at least `min-length` if they can
//! all have that many. Of the ways to split it so, the one chosen starts the fewest
//! volumes on a page that does not follow a forced page break, such as the middle of a
//! chapter, and then has the most even volumes.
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
//! `@volume:last` applies to the last volume in the same way. A book of one volume is
//! in both, the later rule winning, as in CSS. The split tries the fewest volumes
//! first, so for each number of volumes it knows which one is last.

use std::ops::Range;

use crate::css::PageRule;

/// The settings of the first volume and of the others.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Volumes {
    first: Settings,
    last: Settings,
    /// Of the one volume of a book in one, both the first and the last.
    only: Settings,
    rest: Settings,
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
    fn read(mut self, rule: &PageRule, warnings: &mut Vec<String>) -> Settings {
        for d in rule.declarations() {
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
        for (name, declarations) in rule.at_rules() {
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
    /// The volume settings the `@volume` rules give, later declarations winning and
    /// those of `@volume:first` and `@volume:last` over the others for the first and the
    /// last volume, with a warning for everything not supported.
    pub fn from_rules(rules: &[PageRule]) -> (Volumes, Vec<String>) {
        let mut warnings = Vec::new();
        let rules: Vec<(String, &PageRule)> = rules
            .iter()
            .filter(|rule| rule.name() == "volume")
            .map(|rule| (rule.prelude().split_whitespace().collect(), rule))
            .collect();
        // The rules without a selector, then those with one of `selectors`, in order,
        // with the warnings of the rules with a selector in `warn`, so that each rule
        // gives its warnings once.
        let mut cascade = |selectors: &[&str], warn: &[&str]| {
            let plain = rules.iter().filter(|(p, _)| p.is_empty());
            let selected = rules
                .iter()
                .filter(|(p, _)| selectors.contains(&p.as_str()));
            let mut ignored = Vec::new();
            let mut settings = Settings::default();
            for (prelude, rule) in plain.chain(selected) {
                // with its warnings, unless another cascade gives them
                settings = match warn.contains(&prelude.as_str()) {
                    true => settings.read(rule, &mut warnings),
                    false => settings.read(rule, &mut ignored),
                };
            }
            settings
        };
        let rest = cascade(&[], &[""]);
        let first = cascade(&[":first"], &[":first"]);
        let last = cascade(&[":last"], &[":last"]);
        let only = cascade(&[":first", ":last"], &[]);
        for (prelude, _) in rules
            .iter()
            .filter(|(p, _)| !matches!(p.as_str(), "" | ":first" | ":last"))
        {
            warnings.push(format!(
                "@volume {prelude}: volume selectors other than :first and :last are not supported"
            ));
        }
        let volumes = Volumes {
            first,
            last,
            only,
            rest,
        };
        (volumes, warnings)
    }

    /// The settings of volume `k` of `count`, from 0.
    fn settings(&self, k: usize, count: usize) -> &Settings {
        match (k == 0, k + 1 == count) {
            (true, true) => &self.only,
            (true, false) => &self.first,
            (false, true) => &self.last,
            (false, false) => &self.rest,
        }
    }

    /// The front matter of volume `k` of `count`, from 0.
    pub fn begin(&self, k: usize, count: usize) -> &Area {
        &self.settings(k, count).begin
    }

    /// The back matter of volume `k` of `count`, from 0.
    pub fn end(&self, k: usize, count: usize) -> &Area {
        &self.settings(k, count).end
    }

    /// The names of the pages of all areas.
    pub fn page_names(&self) -> impl Iterator<Item = &str> {
        let settings = [&self.first, &self.last, &self.only, &self.rest];
        settings
            .into_iter()
            .flat_map(|s| [s.begin.page(), s.end.page()])
            .flatten()
    }

    /// The pages of each volume, for a book whose pages each start after a forced page
    /// break or not, as `forced` says, with volumes starting on right pages only if
    /// `duplex`.
    pub fn split(&self, forced: &[bool], duplex: bool) -> Vec<Range<usize>> {
        let pages = forced.len();
        let one = || std::iter::once(0..pages).collect();
        if self.only.max_length.is_none_or(|max| pages <= max) {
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
        // Where a volume may start, and how much it costs to start one there.
        let cost = |page: usize| match (duplex && page % 2 == 1, forced[page]) {
            (true, _) => None,
            (false, true) => Some(0),
            (false, false) => Some(1),
        };
        (2..=pages)
            .find_map(|count| {
                split(pages, count, |k| limits(k, count, true), cost)
                    .or_else(|| split(pages, count, |k| limits(k, count, false), cost))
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
/// `limits(k)` pages at the fewest and most, if there is one: the fewest volumes
/// started where `cost` is 1, then the most even volumes; no volume starts where it is
/// `None`.
fn split(
    pages: usize,
    count: usize,
    limits: impl Fn(usize) -> (usize, usize),
    cost: impl Fn(usize) -> Option<usize>,
) -> Option<Vec<Range<usize>>> {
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

    fn volumes(max: usize, min: usize) -> Volumes {
        let settings = Settings {
            max_length: Some(max),
            min_length: min,
            ..Settings::default()
        };
        Volumes {
            first: settings.clone(),
            last: settings.clone(),
            only: settings.clone(),
            rest: settings,
        }
    }

    /// Pages that start chapters at the given indexes, the first included.
    fn chapters(pages: usize, starts: &[usize]) -> Vec<bool> {
        (0..pages).map(|i| i == 0 || starts.contains(&i)).collect()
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
        let (volumes, warnings) = Volumes::from_rules(
            &crate::css::parse(
                "@volume { max-length: 10 } @volume:first { max-length: 4 }",
                std::path::Path::new(""),
                &mut |_| Err(String::new()),
            )
            .1,
        );
        assert!(warnings.is_empty());
        // a first volume of 4 pages at most, the others of 10
        assert_eq!(
            volumes.split(&chapters(20, &[]), false),
            vec![0..4, 4..12, 12..20]
        );
    }

    #[test]
    fn last_volume_lengths() {
        let (volumes, warnings) = Volumes::from_rules(
            &crate::css::parse(
                "@volume { max-length: 10 } @volume:last { max-length: 4 }",
                std::path::Path::new(""),
                &mut |_| Err(String::new()),
            )
            .1,
        );
        assert!(warnings.is_empty());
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
