//! Translation: each run of segments into braille, with one call to the translator, so
//! that contractions span element boundaries; then the braille split back to the
//! segments.
//!
//! A segment's emphasis is the `text-transform` of its element: each keyword is an
//! emphasis class of the table. A class the table does not declare gives a warning and
//! is left out.
//!
//! The braille of a segment starts where its first character's translation starts.
//! When one rule translates characters of several segments, such as a contraction of
//! `wo` + `rd`, its braille goes to the last of them; the others get none.
//!
//! A line may break at a space of the text, unless a rule translates it together with
//! a neighbouring character: its braille is then not a word gap.
//!
//! A word may also be hyphenated, where `hyphens` allows: at its soft hyphens, which
//! are removed before translation, or with `hyphens: auto` and no soft hyphen in the
//! word, where the dictionary of its `xml:lang` allows. A hyphenation point is kept
//! only where no rule translates across it, so the braille of the word is the same
//! whether it is broken there or not.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use hyphenation::{Hyphenator, Language, Load, Standard};
use louis::{EmphasisSpan, TranslationOptions, Translator};
use roxmltree::Node;

use crate::boxes::{Block, Inline, Run};
use crate::css::PseudoElement;
use crate::style::{Hyphens, Styles, label};

const SOFT_HYPHEN: char = '\u{AD}';

/// The hyphenation dictionaries, by `xml:lang` value.
type Dictionaries = BTreeMap<String, Standard>;

/// A word: the braille of the space before it, its braille, where it may be
/// hyphenated, and where it starts in the run's braille.
pub type Word<'b> = (&'b [char], &'b [char], Vec<usize>, usize);

/// A translated run: its braille, and which part of it each segment's text became.
pub struct Braille<'a, 'input> {
    braille: Vec<char>,
    /// Per segment, a range of `braille`. The ranges follow each other and cover all
    /// of it. Only the tests read it so far; page references will.
    #[cfg_attr(not(test), allow(dead_code))]
    segments: Vec<(Node<'a, 'input>, Option<PseudoElement>, Range<usize>)>,
    /// The braille of the spaces a line may break at, in order.
    breaks: Vec<Range<usize>>,
    /// The positions in `braille` where a word may be hyphenated, in order.
    hyphens: Vec<usize>,
    /// The anchors of elements that set named strings, with their position in
    /// `braille`, in order.
    anchors: Vec<(usize, Node<'a, 'input>)>,
}

impl<'a, 'input> Braille<'a, 'input> {
    /// Each segment's element and its braille.
    #[cfg(test)]
    pub fn segments(
        &self,
    ) -> impl Iterator<Item = (Node<'a, 'input>, Option<PseudoElement>, &[char])> {
        self.segments
            .iter()
            .map(|(node, pseudo, range)| (*node, *pseudo, &self.braille[range.clone()]))
    }

    pub fn anchors(&self) -> &[(usize, Node<'a, 'input>)] {
        &self.anchors
    }

    /// The braille cut at the break points: each word, with the braille of the space
    /// before it (empty for the first), where in the word it may be hyphenated, and
    /// where it starts in the braille.
    pub fn words(&self) -> Vec<Word<'_>> {
        let mut words = Vec::with_capacity(self.breaks.len() + 1);
        let mut gap = 0..0;
        for space in self
            .breaks
            .iter()
            .chain([&(self.braille.len()..self.braille.len())])
        {
            let word = gap.end..space.start;
            let hyphens = self
                .hyphens
                .iter()
                .filter(|&&h| word.start < h && h < word.end)
                .map(|h| h - word.start)
                .collect();
            let start = word.start;
            words.push((
                &self.braille[gap.clone()],
                &self.braille[word],
                hyphens,
                start,
            ));
            gap = space.clone();
        }
        words
    }
}

/// Translate every run of `block`, with a warning per emphasis class the table does not
/// declare and per language without a hyphenation dictionary.
pub fn translate<'a, 'input>(
    block: Block<'a, 'input>,
    styles: &Styles,
    translator: &Translator,
) -> (Block<'a, 'input, Braille<'a, 'input>>, Vec<String>) {
    let declared: BTreeSet<&str> = translator.emphasis_classes().collect();
    let mut warnings = undeclared(&block, styles, &declared);
    let (dictionaries, missing) = dictionaries(&block, styles);
    warnings.extend(missing);
    let block =
        block.map_runs(&|run| translate_run(run, styles, translator, &declared, &dictionaries));
    (block, warnings)
}

/// The dictionaries of the languages that text with `hyphens: auto` is in, with a
/// warning per language that has none, or text with no language.
fn dictionaries(block: &Block, styles: &Styles) -> (Dictionaries, Vec<String>) {
    let langs: BTreeSet<Option<&str>> = block
        .runs()
        .flatten()
        .filter_map(Inline::segment)
        .map(|segment| styles.of(segment.node(), segment.pseudo()))
        .filter(|style| style.hyphens() == Hyphens::Auto)
        .map(|style| style.lang())
        .collect();
    let mut dictionaries = Dictionaries::new();
    let mut warnings = Vec::new();
    for lang in langs {
        match lang.and_then(dictionary) {
            Some(dictionary) => {
                dictionaries.insert(lang.unwrap_or_default().to_string(), dictionary);
            }
            None => warnings.push(match lang {
                Some(lang) => format!("hyphens: auto: no hyphenation dictionary for {lang}"),
                None => "hyphens: auto: text without xml:lang is not hyphenated".to_string(),
            }),
        }
    }
    (dictionaries, warnings)
}

/// The embedded dictionary for a language tag: the tag itself if the crate knows it,
/// else its language with the default variant (`de` is `de-1996`).
fn dictionary(lang: &str) -> Option<Standard> {
    let lang = lang.to_ascii_lowercase();
    let primary = lang.split('-').next().unwrap_or_default();
    let language = Language::try_from_code(&lang).or_else(|| {
        let code = match (lang.as_str(), primary) {
            ("de-ch", _) => "de-ch-1901",
            (_, "de") => "de-1996",
            (_, "en") => "en-us",
            (_, "el") => "el-monoton",
            (_, "mn") => "mn-cyrl",
            (_, "sr") => "sr-cyrl",
            (_, primary) => primary,
        };
        Language::try_from_code(code)
    })?;
    Standard::from_embedded(language).ok()
}

/// A warning per element name and emphasis class the table does not declare.
fn undeclared(block: &Block, styles: &Styles, declared: &BTreeSet<&str>) -> Vec<String> {
    let undeclared: BTreeSet<(String, &str)> = block
        .runs()
        .flatten()
        .filter_map(Inline::segment)
        .flat_map(|segment| {
            let classes = styles.of(segment.node(), segment.pseudo()).text_transform();
            classes
                .iter()
                .filter(|class| !declared.contains(class.as_str()))
                .map(move |class| {
                    let pseudo = segment.pseudo().map_or("", crate::style::name);
                    (label(segment.node()) + pseudo, class.as_str())
                })
        })
        .collect();
    undeclared
        .into_iter()
        .map(|(element, class)| {
            format!("{element}: emphasis class {class} is not declared by the table")
        })
        .collect()
}

fn translate_run<'a, 'input>(
    run: Run<'a, 'input>,
    styles: &Styles,
    translator: &Translator,
    declared: &BTreeSet<&str>,
    dictionaries: &Dictionaries,
) -> Braille<'a, 'input> {
    let segments: Vec<_> = run.iter().filter_map(Inline::segment).collect();
    let mut text = String::new();
    let mut starts = Vec::with_capacity(segments.len());
    let mut spans = Vec::new();
    // Per character of `text`, the index of its segment.
    let mut owners = Vec::new();
    // Before which characters of `text` a soft hyphen was.
    let mut soft = BTreeSet::new();
    // Each anchor, and before which character of `text` it is.
    let mut anchors = Vec::new();
    for inline in &run {
        let segment = match inline {
            Inline::Text(segment) => segment,
            Inline::Anchor(node) => {
                anchors.push((owners.len(), *node));
                continue;
            }
        };
        let k = starts.len();
        let style = styles.of(segment.node(), segment.pseudo());
        let start = owners.len();
        for c in segment.text().chars() {
            if c == SOFT_HYPHEN {
                if style.hyphens() != Hyphens::None {
                    soft.insert(owners.len());
                }
            } else {
                text.push(c);
                owners.push(k);
            }
        }
        let range = start..owners.len();
        spans.extend(
            style
                .text_transform()
                .iter()
                .filter(|class| declared.contains(class.as_str()))
                .map(|class| EmphasisSpan::new(class, range.clone())),
        );
        starts.push(start);
    }
    let points = hyphenation_points(&text, &soft, |i| {
        let segment = segments[owners[i]];
        let style = styles.of(segment.node(), segment.pseudo());
        (style.hyphens() == Hyphens::Auto)
            .then(|| style.lang().and_then(|lang| dictionaries.get(lang)))
            .flatten()
    });

    let options = TranslationOptions::default().with_emphasis(spans.into_iter().collect());
    let result = translator.translate_with_options(&text, &options);
    let braille: Vec<char> = result.output().chars().collect();
    let output_length = braille.len();
    let positions = result.output_positions();

    // Where each segment's braille starts, never before the previous one's.
    let mut boundaries: Vec<usize> = Vec::with_capacity(segments.len() + 1);
    for (k, &start) in starts.iter().enumerate() {
        let position = match k {
            0 => 0,
            _ => positions
                .get(start)
                .map_or(output_length, |&p| p.min(output_length)),
        };
        boundaries.push(position.max(boundaries.last().copied().unwrap_or(0)));
    }
    boundaries.push(output_length);

    // A space's braille runs to where the next character's starts. It is a break point
    // when no rule translates the space together with a neighbour, so that both
    // neighbours start their own braille.
    let starts_own = |i: usize| i == 0 || positions[i] != positions[i - 1];
    let breaks = text
        .chars()
        .enumerate()
        .filter(|&(i, c)| c == ' ' && starts_own(i) && i + 1 < positions.len() && starts_own(i + 1))
        .map(|(i, _)| positions[i].min(output_length)..positions[i + 1].min(output_length))
        .filter(|space| !space.is_empty())
        .collect();
    let mut hyphens: Vec<usize> = points
        .into_iter()
        .filter(|&i| starts_own(i))
        .map(|i| positions[i].min(output_length))
        .collect();
    hyphens.dedup();

    let anchors = anchors
        .into_iter()
        .map(|(i, node)| {
            (
                positions
                    .get(i)
                    .map_or(output_length, |&p| p.min(output_length)),
                node,
            )
        })
        .collect();

    Braille {
        braille,
        breaks,
        hyphens,
        anchors,
        segments: segments
            .iter()
            .zip(boundaries.windows(2))
            .map(|(segment, b)| (segment.node(), segment.pseudo(), b[0]..b[1]))
            .collect(),
    }
}

/// Before which characters of `text` a word may be hyphenated, in order: at the soft
/// hyphens of a word, or if it has none, where the dictionary `dictionary(i)` gives
/// for the word's first character `i` allows.
fn hyphenation_points<'d>(
    text: &str,
    soft: &BTreeSet<usize>,
    dictionary: impl Fn(usize) -> Option<&'d Standard>,
) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut points = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_alphabetic() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_alphabetic() {
            i += 1;
        }
        let inner = start + 1..i;
        let manual: Vec<usize> = soft.range(inner).copied().collect();
        if !manual.is_empty() {
            points.extend(manual);
        } else if let Some(dictionary) = dictionary(start) {
            let word: String = chars[start..i].iter().collect();
            let offsets: Vec<usize> = word.char_indices().map(|(b, _)| b).collect();
            let breaks = dictionary.hyphenate(&word).breaks;
            points.extend(
                breaks
                    .iter()
                    .filter_map(|b| offsets.binary_search(b).ok())
                    .map(|k| start + k),
            );
        }
    }
    points
}

#[cfg(test)]
/// The tree, with each run as its segments' braille, each prefixed with its element
/// when that is not the block's own.
pub fn dump(block: &Block<Braille>) -> String {
    block.dump(&|block, run: &Braille| {
        let segments: Vec<_> = run
            .segments()
            .map(|(node, pseudo, braille)| {
                let braille: String = braille.iter().collect();
                crate::boxes::segment_label(block.node(), block.pseudo(), node, pseudo)
                    + &format!("{braille:?}")
            })
            .collect();
        segments.join(" ")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use louis::Direction;

    /// Each fixture also holds `table.utb`, a table without includes.
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/translate", |dir, document, styles| {
            let table = std::fs::read_to_string(dir.join("table.utb")).unwrap();
            let translator = Translator::from_table_source(&table, Direction::Forward).unwrap();
            let (block, warnings) = translate(Block::build(document, styles), styles, &translator);
            let warnings: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
            warnings + &dump(&block)
        });
    }
}
