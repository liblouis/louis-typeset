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

use std::collections::BTreeSet;
use std::ops::Range;

use louis::{EmphasisSpan, TranslationOptions, Translator};
use roxmltree::Node;

use crate::boxes::{Block, Run, segment_label};
use crate::style::{Styles, label};

/// A translated run: its braille, and which part of it each segment's text became.
pub struct Braille<'a, 'input> {
    braille: String,
    /// Per segment, a range of characters of `braille`. The ranges follow each other
    /// and cover all of it.
    segments: Vec<(Node<'a, 'input>, Range<usize>)>,
}

impl<'a, 'input> Braille<'a, 'input> {
    /// Each segment's element and its braille.
    pub fn segments(&self) -> impl Iterator<Item = (Node<'a, 'input>, &str)> {
        let chars: Vec<(usize, char)> = self.braille.char_indices().collect();
        let byte = move |i: usize| chars.get(i).map_or(self.braille.len(), |&(b, _)| b);
        self.segments
            .iter()
            .map(move |(node, range)| (*node, &self.braille[byte(range.start)..byte(range.end)]))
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
            let classes = &styles.get(segment.node()).text_transform;
            classes
                .iter()
                .filter(|class| !declared.contains(class.as_str()))
                .map(move |class| (label(segment.node()), class.as_str()))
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
        let classes = &styles.get(segment.node()).text_transform;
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
    let output_length = result.output().chars().count();

    // Where each segment's braille starts, never before the previous one's.
    let mut boundaries: Vec<usize> = Vec::with_capacity(run.len() + 1);
    for (k, &start) in starts.iter().enumerate() {
        let position = match k {
            0 => 0,
            _ => result.output_positions()[start].min(output_length),
        };
        boundaries.push(position.max(boundaries.last().copied().unwrap_or(0)));
    }
    boundaries.push(output_length);

    Braille {
        braille: result.output().to_string(),
        segments: run
            .iter()
            .zip(boundaries.windows(2))
            .map(|(segment, b)| (segment.node(), b[0]..b[1]))
            .collect(),
    }
}

/// The tree, with each run as its segments' braille, each prefixed with its element
/// when that is not the block's own.
pub fn dump(block: &Block<Braille>) -> String {
    block.dump(&|block, run: &Braille| {
        let segments: Vec<_> = run
            .segments()
            .map(|(node, braille)| segment_label(block.node(), node) + &format!("{braille:?}"))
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
