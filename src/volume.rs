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
//! `@begin` in `@volume` gives each volume's front matter: `content: flow(name) ...`,
//! the named flows in order, laid out for that volume on pages of their own, by the
//! `@page` rules named by `page: <name>`, if given. Front matter pages are numbered
//! from 1 in each volume and are not counted in `max-length`. Double-sided, a blank
//! page follows an odd number of them.

use std::ops::Range;

use crate::css::PageRule;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Volumes {
    max_length: Option<usize>,
    min_length: usize,
    /// The named flows of the front matter, and the name of its pages.
    begin: Vec<String>,
    begin_page: Option<String>,
}

impl Volumes {
    /// The volume settings the `@volume` rules give, later declarations winning, with a
    /// warning for everything not supported.
    pub fn from_rules(rules: &[PageRule]) -> (Volumes, Vec<String>) {
        let mut volumes = Volumes::default();
        let mut warnings = Vec::new();
        for rule in rules.iter().filter(|rule| rule.name() == "volume") {
            if !rule.prelude().is_empty() {
                warnings.push(format!(
                    "@volume {}: volume selectors are not supported",
                    rule.prelude()
                ));
                continue;
            }
            for d in rule.declarations() {
                let pages = d.value().parse::<usize>().ok().filter(|&n| n > 0);
                match (d.name(), pages) {
                    ("max-length", Some(n)) => volumes.max_length = Some(n),
                    ("min-length", Some(n)) => volumes.min_length = n,
                    _ => warnings.push(format!(
                        "@volume: unsupported declaration {}: {}",
                        d.name(),
                        d.value()
                    )),
                }
            }
            for (name, declarations) in rule.at_rules() {
                if name != "begin" {
                    warnings.push(format!("@volume: @{name} is not supported"));
                    continue;
                }
                for d in declarations {
                    match (d.name(), flows(d.value()), d.value().trim()) {
                        ("content", Some(flows), _) => volumes.begin = flows,
                        ("page", _, "auto") => volumes.begin_page = None,
                        ("page", _, name) if !name.contains(char::is_whitespace) => {
                            volumes.begin_page = Some(name.to_string())
                        }
                        _ => warnings.push(format!(
                            "@begin: unsupported declaration {}: {}",
                            d.name(),
                            d.value()
                        )),
                    }
                }
            }
        }
        (volumes, warnings)
    }

    /// The named flows of each volume's front matter.
    pub fn begin(&self) -> &[String] {
        &self.begin
    }

    /// The name of the front matter's pages, if they are named.
    pub fn begin_page(&self) -> Option<&str> {
        self.begin_page.as_deref()
    }

    /// The pages of each volume, for a book whose pages each start after a forced page
    /// break or not, as `forced` says, with volumes starting on right pages only if
    /// `duplex`.
    pub fn split(&self, forced: &[bool], duplex: bool) -> Vec<Range<usize>> {
        let pages = forced.len();
        let Some(max) = self.max_length.filter(|&max| pages > max) else {
            return std::iter::once(0..pages).collect();
        };
        // Where a volume may start, and how much it costs to start one there.
        let cost = |page: usize| match (duplex && page % 2 == 1, forced[page]) {
            (true, _) => None,
            (false, true) => Some(0),
            (false, false) => Some(1),
        };
        let min = self.min_length.clamp(1, max);
        (pages.div_ceil(max)..=pages)
            .find_map(|count| {
                split(pages, count, min, max, cost).or_else(|| split(pages, count, 1, max, cost))
            })
            .unwrap_or_else(|| std::iter::once(0..pages).collect())
    }
}

/// The names in `flow(name) ...`, `none` for none; `None` if it has anything else.
fn flows(value: &str) -> Option<Vec<String>> {
    if value.trim() == "none" {
        return Some(Vec::new());
    }
    value
        .split_whitespace()
        .map(|item| {
            let name = item.strip_prefix("flow(")?.strip_suffix(')')?;
            Some(name.to_string()).filter(|name| !name.is_empty())
        })
        .collect()
}

/// The cheapest split of `pages` pages into `count` volumes of `min` to `max` pages, if
/// there is one: the fewest volumes started where `cost` is 1, then the most even
/// volumes; no volume starts where it is `None`.
fn split(
    pages: usize,
    count: usize,
    min: usize,
    max: usize,
    cost: impl Fn(usize) -> Option<usize>,
) -> Option<Vec<Range<usize>>> {
    // best[k][end]: the cost of the first `end` pages as `k` volumes, and where the
    // last one starts. Evenness is the squared difference of each volume's length,
    // times `count`, from the book's length.
    type Best = Option<((usize, usize), usize)>;
    let mut best: Vec<Vec<Best>> = vec![vec![None; pages + 1]; count + 1];
    best[0][0] = Some(((0, 0), 0));
    for k in 1..=count {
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
        Volumes {
            max_length: Some(max),
            min_length: min,
            ..Volumes::default()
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
