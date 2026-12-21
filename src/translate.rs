//! Translation: each run of segments into braille, with one call to the translator, so
//! that contractions span element boundaries; then the braille split back to the
//! segments.
//!
//! A segment's emphasis is the `text-transform` of its element: each keyword is an
//! emphasis class of the table. A class the table does not declare gives a warning and
//! is left out. `computer_braille` puts text in computer braille, with the table's
//! `comp6` rules between its `begcomp` and `endcomp` indicators; it needs no
//! declaration.
//!
//! A segment with `text-transform: none` is braille already: it is not translated, but
//! kept cell for cell, white space as blank cells, and ends the text a rule may
//! translate on either side. If it has a character that is neither braille nor white
//! space, it is translated after all, with a warning.
//!
//! The braille of a segment starts where its first character's translation starts.
//! When one rule translates characters of several segments, such as a contraction of
//! `wo` + `rd`, its braille goes to the last of them; the others get none.
//!
//! A line may break at a space of the text, unless a rule translates it together with
//! a neighbouring character: its braille is then not a word gap. A forced line break
//! is translated with the rest of the run, as a space, where a line always breaks, so
//! that emphasis over several lines is one passage, its indicators once; spans of an
//! emphasis class that only forced line breaks part are one span. But where a rule
//! would translate a forced line break together with a neighbour, it ends the text a
//! rule may translate, as the end of the run does: the text on either side is
//! translated in calls of its own, and the forced line break becomes a blank cell.
//!
//! A zero width space (U+200B) is removed before translation, and a line may break
//! where it was, with no cell for it, as Braille CSS has it: unless a rule translates
//! across it, as for a hyphenation point, or a space beside it is a break point
//! already.
//!
//! A reference becomes its number, the page its target is on or the volume, as far as
//! it is known, else nothing; it is translated with the text around it. A leader becomes
//! one cell in the braille, a placeholder that line breaking expands.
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
use xmloxide::{Document, NodeId};

use crate::boxes::{Block, Inline, Run};
use crate::css::PseudoElement;
use crate::style::{Hyphens, Reference, Styles, label};

/// The placeholder cell of the first leader of a run, in a private use plane.
const LEADER: u32 = 0xF0000;

const SOFT_HYPHEN: char = '\u{AD}';

/// A place a line may break, with no cell of its own, as Braille CSS has it.
const ZERO_WIDTH_SPACE: char = '\u{200B}';

/// The hyphenation dictionaries, by `xml:lang` value.
type Dictionaries = BTreeMap<String, Standard>;

/// A word of a run's braille, borrowed from it.
pub struct Word<'b> {
    /// The braille of the space before it, empty for the first word.
    pub gap: &'b [char],
    pub cells: &'b [char],
    /// Where in `cells` it may be hyphenated, in order.
    pub hyphens: Vec<usize>,
    /// Where in `cells` the braille of a character starts, in order: where it may be
    /// cut if it is longer than the line.
    pub cuts: Vec<usize>,
    /// Where it starts in the run's braille.
    pub start: usize,
    /// Whether a forced line break is before it.
    pub forced: bool,
}

/// A translated run: its braille, and which part of it each segment's text became.
#[derive(Clone)]
pub struct Braille {
    braille: Vec<char>,
    /// Per segment, a range of `braille`. The ranges follow each other and cover all
    /// of it. Only the tests read it so far; page references will.
    #[cfg_attr(not(test), allow(dead_code))]
    segments: Vec<(NodeId, Option<PseudoElement>, Range<usize>)>,
    /// The braille of the spaces a line may break at, in order, and whether it must.
    breaks: Vec<(Range<usize>, bool)>,
    /// The positions in `braille` where a word may be hyphenated, in order.
    hyphens: Vec<usize>,
    /// The positions in `braille` where the braille of a character starts, in order.
    cuts: Vec<usize>,
    /// The anchors of elements that set named strings or that references point to,
    /// with their position in `braille`, in order.
    anchors: Vec<(usize, NodeId)>,
    /// The cells of each leader, whose placeholder in `braille` is `LEADER` plus its
    /// index.
    leaders: Vec<Vec<char>>,
}

impl Braille {
    /// Each segment's element and its braille.
    #[cfg(test)]
    pub fn segments(&self) -> impl Iterator<Item = (NodeId, Option<PseudoElement>, &[char])> {
        self.segments
            .iter()
            .map(|(node, pseudo, range)| (*node, *pseudo, &self.braille[range.clone()]))
    }

    pub fn anchors(&self) -> &[(usize, NodeId)] {
        &self.anchors
    }

    /// The cells of the leader `cell` is the placeholder of, if it is one.
    pub fn leader(&self, cell: char) -> Option<&[char]> {
        let k = (cell as u32).checked_sub(LEADER)?;
        self.leaders.get(k as usize).map(Vec::as_slice)
    }

    /// The braille cut into words at the break points.
    pub fn words(&self) -> Vec<Word<'_>> {
        let mut words = Vec::with_capacity(self.breaks.len() + 1);
        let mut gap = 0..0;
        let mut forced = false;
        let end = (self.braille.len()..self.braille.len(), false);
        for (space, must) in self.breaks.iter().chain([&end]) {
            let word = gap.end..space.start;
            let inside = |positions: &[usize]| {
                positions
                    .iter()
                    .filter(|&&p| word.start < p && p < word.end)
                    .map(|p| p - word.start)
                    .collect()
            };
            let hyphens = inside(&self.hyphens);
            let cuts = inside(&self.cuts);
            words.push(Word {
                gap: &self.braille[gap.clone()],
                start: word.start,
                cells: &self.braille[word],
                hyphens,
                cuts,
                forced,
            });
            gap = space.clone();
            forced = *must;
        }
        words
    }
}

/// Translate every run of `block`, each reference to the number `number` gives, with a warning
/// per emphasis class the table does not declare and per language without a
/// hyphenation dictionary.
pub fn translate(
    document: &Document,
    block: &Block,
    styles: &Styles,
    translator: &Translator,
    number: &dyn Fn(&Reference) -> Option<usize>,
) -> (Block<Braille>, Vec<String>) {
    let declared: BTreeSet<&str> = translator.emphasis_classes().collect();
    let mut warnings = undeclared(document, block, styles, &declared);
    warnings.extend(not_braille(document, block, styles));
    let (dictionaries, missing) = dictionaries(block, styles);
    warnings.extend(missing);
    let block = block
        .map_runs(&|run| translate_run(run, styles, translator, &declared, &dictionaries, number));
    (block, warnings)
}

/// `text` with the emphasis `spans`, translated in a call per stretch between the
/// forced line breaks at `splits`, each of which becomes a blank cell, and the
/// characters at `kept`, which are braille already and kept as they are: the braille,
/// and for each character of `text` where its braille starts.
fn translate_between(
    translator: &Translator,
    text: &str,
    spans: &[(String, Range<usize>)],
    splits: &BTreeSet<usize>,
    kept: &BTreeSet<usize>,
) -> (Vec<char>, Vec<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let mut output = Vec::new();
    let mut positions = Vec::with_capacity(chars.len());
    let mut from = 0;
    for to in splits.iter().copied().chain([chars.len()]) {
        // Stretches of characters kept and of characters translated.
        let mut start = from;
        while start < to {
            let keep = kept.contains(&start);
            let end = (start..to).find(|i| kept.contains(i) != keep).unwrap_or(to);
            if keep {
                for &c in &chars[start..end] {
                    positions.push(output.len());
                    output.push(if c.is_whitespace() {
                        crate::flow::BLANK
                    } else {
                        c
                    });
                }
            } else {
                let piece: String = chars[start..end].iter().collect();
                let emphasis = spans.iter().filter_map(|(class, range)| {
                    let range = range.start.max(start)..range.end.min(end);
                    (!range.is_empty())
                        .then(|| EmphasisSpan::new(class, range.start - start..range.end - start))
                });
                let options = TranslationOptions::default().with_emphasis(emphasis.collect());
                let result = translator.translate_with_options(&piece, &options);
                let offset = output.len();
                positions.extend(result.output_positions().iter().map(|p| p + offset));
                output.extend(result.output().chars());
            }
            start = end;
        }
        if to < chars.len() {
            positions.push(output.len());
            output.push(crate::flow::BLANK);
        }
        from = to + 1;
    }
    (output, positions)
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

/// Whether `text` is braille already: braille cells and white space only.
fn is_braille(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_whitespace()
            || c == SOFT_HYPHEN
            || c == ZERO_WIDTH_SPACE
            || ('\u{2800}'..='\u{28FF}').contains(&c)
    })
}

/// A warning per element name with `text-transform: none` and text that is not braille.
fn not_braille(document: &Document, block: &Block, styles: &Styles) -> Vec<String> {
    let elements: BTreeSet<String> = block
        .runs()
        .flatten()
        .filter_map(|inline| match inline {
            Inline::Text(segment) => Some(segment),
            _ => None,
        })
        .filter(|segment| styles.of(segment.node(), segment.pseudo()).untranslated())
        .filter(|segment| !is_braille(segment.text()))
        .map(|segment| {
            let pseudo = segment.pseudo().map_or("", crate::style::name);
            label(document, segment.node()) + pseudo
        })
        .collect();
    elements
        .into_iter()
        .map(|element| {
            format!("{element}: text-transform: none: text that is not braille is translated")
        })
        .collect()
}

/// A warning per element name and emphasis class the table does not declare.
fn undeclared(
    document: &Document,
    block: &Block,
    styles: &Styles,
    declared: &BTreeSet<&str>,
) -> Vec<String> {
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
                    (label(document, segment.node()) + pseudo, class.as_str())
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

fn translate_run(
    run: &Run,
    styles: &Styles,
    translator: &Translator,
    declared: &BTreeSet<&str>,
    dictionaries: &Dictionaries,
    number: &dyn Fn(&Reference) -> Option<usize>,
) -> Braille {
    let segments: Vec<_> = run.iter().filter_map(Inline::segment).collect();
    let mut text = String::new();
    let mut starts = Vec::with_capacity(segments.len());
    let mut spans = Vec::new();
    // Per character of `text`, the index of its segment.
    let mut owners = Vec::new();
    // Before which characters of `text` a soft hyphen was.
    let mut soft = BTreeSet::new();
    // Each anchor and leader, and before which character of `text` it is.
    let mut anchors = Vec::new();
    let mut leaders = Vec::new();
    // The characters of `text` that are forced line breaks.
    let mut forced = BTreeSet::new();
    // Before which characters of `text` a zero width space was.
    let mut zero_width = BTreeSet::new();
    // The characters of `text` before which a line may not break, by `white-space`.
    let mut nowrap = BTreeSet::new();
    // The characters of `text` that are braille already, kept as they are.
    let mut kept = BTreeSet::new();
    for inline in run {
        let (segment, segment_text) = match inline {
            Inline::Text(segment) => (segment, segment.text().to_string()),
            Inline::Reference(segment, reference, counter_style) => {
                let n = number(reference).map(|n| counter_style.format(n as i32));
                (segment, n.unwrap_or_default())
            }
            Inline::Leader(pattern) => {
                leaders.push((owners.len(), pattern.chars().collect::<Vec<_>>()));
                continue;
            }
            Inline::Anchor(node) => {
                anchors.push((owners.len(), *node));
                continue;
            }
            Inline::Break => {
                forced.insert(owners.len());
                text.push(' ');
                owners.push(starts.len().saturating_sub(1));
                continue;
            }
        };
        let k = starts.len();
        let style = styles.of(segment.node(), segment.pseudo());
        let start = owners.len();
        for c in segment_text.chars() {
            if !style.white_space().wraps() {
                nowrap.insert(owners.len());
            }
            if c == ZERO_WIDTH_SPACE {
                zero_width.insert(owners.len());
            } else if c == SOFT_HYPHEN {
                if style.hyphens() != Hyphens::None {
                    soft.insert(owners.len());
                }
            } else {
                text.push(c);
                owners.push(k);
            }
        }
        let range = start..owners.len();
        if matches!(inline, Inline::Text(_)) && style.untranslated() && is_braille(&segment_text) {
            kept.extend(range.clone());
        }
        if range.is_empty() {
            starts.push(start);
            continue;
        }
        spans.extend(
            style
                .text_transform()
                .iter()
                .filter(|class| declared.contains(class.as_str()))
                .map(|class| (class.clone(), range.clone())),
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

    // Of each class, the spans that touch or that only forced line breaks part, as one
    // span, so that the passage of a listing has its indicators once.
    spans.sort_by_key(|(class, range)| (class.clone(), range.start));
    let mut merged: Vec<(String, Range<usize>)> = Vec::with_capacity(spans.len());
    for (class, range) in spans {
        match merged.last_mut() {
            Some((last_class, last_range))
                if *last_class == class
                    && (last_range.end..range.start).all(|i| forced.contains(&i)) =>
            {
                last_range.end = last_range.end.max(range.end);
            }
            _ => merged.push((class, range)),
        }
    }

    // The text is translated in one call, forced line breaks and all, as spaces; but a
    // forced line break that a rule translates together with a neighbour ends the text a
    // rule may translate, as the end of the run does, and the text is translated again.
    let mut splits = BTreeSet::new();
    let (output, positions) = loop {
        let (translated, translated_positions) =
            translate_between(translator, &text, &merged, &splits, &kept);
        // Whether the braille of character `k` starts with it, not with one before it.
        let starts_braille =
            |k: usize| k == 0 || translated_positions[k] != translated_positions[k - 1];
        // Whether no rule translates the forced line break at `b` with a neighbour.
        let alone = |b: usize| {
            starts_braille(b) && (b + 1 >= translated_positions.len() || starts_braille(b + 1))
        };
        let spanned: Vec<usize> = forced
            .iter()
            .copied()
            .filter(|&b| !splits.contains(&b) && !alone(b))
            .collect();
        if spanned.is_empty() {
            break (translated, translated_positions);
        }
        splits.extend(spanned);
    };
    let output_length = output.len();
    // Where the braille of character `i` starts; at the end for the end.
    let at = |i: usize| {
        positions
            .get(i)
            .map_or(output_length, |&p| p.min(output_length))
    };

    // Each leader adds a placeholder cell before the braille it stands before. So a
    // position moves by the leaders at or before it, and the end of a range by those
    // before it.
    let leader_at: Vec<usize> = leaders.iter().map(|&(i, _)| at(i)).collect();
    let start = |p: usize| p + leader_at.iter().filter(|&&l| l <= p).count();
    let end = |q: usize| q + leader_at.iter().filter(|&&l| l < q).count();
    let placeholder = |k: usize| char::from_u32(LEADER + k as u32);
    let braille: Vec<char> = (0..=output_length)
        .flat_map(|p| {
            let placeholders = leader_at.iter().enumerate().filter(move |&(_, &l)| l == p);
            let placeholders = placeholders.filter_map(|(k, _)| placeholder(k));
            placeholders.chain(output.get(p).copied())
        })
        .collect();

    // Where each segment's braille starts, never before the previous one's.
    let mut boundaries: Vec<usize> = Vec::with_capacity(segments.len() + 1);
    for (k, &first) in starts.iter().enumerate() {
        let position = match k {
            0 => 0,
            _ => start(at(first)),
        };
        boundaries.push(position.max(boundaries.last().copied().unwrap_or(0)));
    }
    boundaries.push(braille.len());

    // A space's braille runs to where the next character's starts. It is a break point
    // when no rule translates the space together with a neighbour, so that both
    // neighbours start their own braille, or when it is a forced line break. Of a
    // sequence of spaces, kept by `white-space: pre-wrap`, only the last is one; a
    // leader ends a sequence.
    let starts_own = |i: usize| i == 0 || positions[i] != positions[i - 1];
    let chars: Vec<char> = text.chars().collect();
    let space = |i: usize| chars.get(i) == Some(&' ') && !forced.contains(&i);
    let leader_before = |i: usize| leaders.iter().any(|&(l, _)| l == i);
    let mut breaks: Vec<(Range<usize>, bool)> = chars
        .iter()
        .enumerate()
        .filter(|&(i, _)| {
            forced.contains(&i)
                || space(i)
                    && !nowrap.contains(&i)
                    && !(space(i + 1) && !leader_before(i + 1))
                    && starts_own(i)
                    && i + 1 < positions.len()
                    && starts_own(i + 1)
        })
        .map(|(i, _)| (start(at(i))..end(at(i + 1)), forced.contains(&i)))
        .filter(|(space, forced)| *forced || !space.is_empty())
        .collect();
    // A zero width space is a break point with no cells, where its neighbours start
    // their own braille, but not beside a space or a forced line break, which are
    // break points already.
    let white = |i: usize| chars[i] == ' ';
    breaks.extend(
        zero_width
            .iter()
            .filter(|&&i| 0 < i && i < chars.len())
            .filter(|&&i| starts_own(i) && !white(i) && !white(i - 1) && !nowrap.contains(&i))
            .map(|&i| (start(at(i))..start(at(i)), false)),
    );
    breaks.sort_by_key(|(space, _)| space.start);
    let mut hyphens: Vec<usize> = points
        .into_iter()
        .filter(|&i| starts_own(i) && !nowrap.contains(&i))
        .map(|i| start(at(i)))
        .collect();
    hyphens.dedup();
    let mut cuts: Vec<usize> = (1..chars.len())
        .filter(|&i| starts_own(i))
        .map(|i| start(at(i)))
        .collect();
    cuts.dedup();

    let anchors = anchors
        .into_iter()
        .map(|(i, node)| (start(at(i)), node))
        .collect();

    Braille {
        cuts,
        braille,
        breaks,
        hyphens,
        anchors,
        leaders: leaders.into_iter().map(|(_, pattern)| pattern).collect(),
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
pub fn dump(document: &Document, block: &Block<Braille>) -> String {
    block.dump(document, &|block, run: &Braille| {
        let segments: Vec<_> = run
            .segments()
            .map(|(node, pseudo, braille)| {
                let braille: String = braille.iter().collect();
                crate::boxes::segment_label(document, block.node(), block.pseudo(), node, pseudo)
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
        crate::fixtures::run("tests/translate", |dir, document, styles, _| {
            let table = std::fs::read_to_string(dir.join("table.utb")).unwrap();
            let translator = Translator::from_table_source(&table, Direction::Forward).unwrap();
            let (block, warnings) = translate(
                document,
                &Block::build(document, styles),
                styles,
                &translator,
                &|_| None,
            );
            let warnings: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
            warnings + &dump(document, &block)
        });
    }
}
