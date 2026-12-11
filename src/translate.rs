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

use std::collections::BTreeSet;
use std::ops::Range;

use louis::{EmphasisSpan, TranslationOptions, Translator};
use roxmltree::Node;

use crate::boxes::{Block, Run};
use crate::css::PseudoElement;
use crate::style::{Styles, label};

/// A translated run: its braille, and which part of it each segment's text became.
pub struct Braille<'a, 'input> {
    braille: Vec<char>,
    /// Per segment, a range of `braille`. The ranges follow each other and cover all
    /// of it. Only the tests read it so far; page references will.
    #[cfg_attr(not(test), allow(dead_code))]
    segments: Vec<(Node<'a, 'input>, Option<PseudoElement>, Range<usize>)>,
    /// The braille of the spaces a line may break at, in order.
    breaks: Vec<Range<usize>>,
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

    /// The braille cut at the break points: each word, with the braille of the space
    /// before it (empty for the first).
    pub fn words(&self) -> Vec<(&[char], &[char])> {
        let mut words = Vec::with_capacity(self.breaks.len() + 1);
        let mut gap = 0..0;
        for space in self
            .breaks
            .iter()
            .chain([&(self.braille.len()..self.braille.len())])
        {
            words.push((
                &self.braille[gap.clone()],
                &self.braille[gap.end..space.start],
            ));
            gap = space.clone();
        }
        words
    }
}

/// Translate every run of `block`, with a warning per emphasis class the table does not
/// declare.
pub fn translate<'a, 'input>(
    block: Block<'a, 'input>,
    styles: &Styles,
    translator: &Translator,
) -> (Block<'a, 'input, Braille<'a, 'input>>, Vec<String>) {
    let declared: BTreeSet<&str> = translator.emphasis_classes().collect();
    let warnings = undeclared(&block, styles, &declared);
    let block = block.map_runs(&|run| translate_run(run, styles, translator, &declared));
    (block, warnings)
}

/// A warning per element name and emphasis class the table does not declare.
fn undeclared(block: &Block, styles: &Styles, declared: &BTreeSet<&str>) -> Vec<String> {
    let undeclared: BTreeSet<(String, &str)> = block
        .runs()
        .flatten()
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
) -> Braille<'a, 'input> {
    let mut text = String::new();
    let mut starts = Vec::with_capacity(run.len());
    let mut spans = Vec::new();
    let mut length = 0;
    for segment in &run {
        let range = length..length + segment.text().chars().count();
        let classes = styles.of(segment.node(), segment.pseudo()).text_transform();
        spans.extend(
            classes
                .iter()
                .filter(|class| declared.contains(class.as_str()))
                .map(|class| EmphasisSpan::new(class, range.clone())),
        );
        starts.push(range.start);
        text += segment.text();
        length = range.end;
    }

    let options = TranslationOptions::default().with_emphasis(spans.into_iter().collect());
    let result = translator.translate_with_options(&text, &options);
    let braille: Vec<char> = result.output().chars().collect();
    let output_length = braille.len();
    let positions = result.output_positions();

    // Where each segment's braille starts, never before the previous one's.
    let mut boundaries: Vec<usize> = Vec::with_capacity(run.len() + 1);
    for (k, &start) in starts.iter().enumerate() {
        let position = match k {
            0 => 0,
            _ => positions[start].min(output_length),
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

    Braille {
        braille,
        breaks,
        segments: run
            .iter()
            .zip(boundaries.windows(2))
            .map(|(segment, b)| (segment.node(), segment.pseudo(), b[0]..b[1]))
            .collect(),
    }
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
