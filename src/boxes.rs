//! The box tree: blocks, and between them runs of inline segments.
//!
//! A run is a block's inline content up to its next child block: CSS's anonymous block
//! box. A block inside an inline element splits the run around it, and its text stays
//! with the inline element. Elements with `display: none` are left out. The root
//! element is a block whatever its `display`, as in CSS.
//!
//! White space is collapsed as for `white-space: normal`: within a run, each sequence
//! of XML white space (also across segments) becomes one space, and a run neither
//! starts nor ends with one. Runs and segments left empty are dropped.

use std::fmt::Write;

use roxmltree::{Document, Node};

use crate::style::{Display, Styles, label};

/// A block box: an element with `display: block`, or the root.
pub struct Block<'a, 'input> {
    pub node: Node<'a, 'input>,
    pub children: Vec<Content<'a, 'input>>,
}

pub enum Content<'a, 'input> {
    Block(Block<'a, 'input>),
    Run(Vec<Segment<'a, 'input>>),
}

/// A piece of text and the element it is in, whose style says how to translate it.
pub struct Segment<'a, 'input> {
    pub node: Node<'a, 'input>,
    pub text: String,
}

impl<'a, 'input> Block<'a, 'input> {
    pub fn build(document: &'a Document<'input>, styles: &'a Styles) -> Block<'a, 'input> {
        Block::new(document.root_element(), styles)
    }

    fn new(node: Node<'a, 'input>, styles: &'a Styles) -> Block<'a, 'input> {
        let mut children = Vec::new();
        flow(node, styles, &mut children);
        let children = children
            .into_iter()
            .filter_map(|content| match content {
                Content::Run(run) => Some(collapse(run))
                    .filter(|run| !run.is_empty())
                    .map(Content::Run),
                block => Some(block),
            })
            .collect();
        Block { node, children }
    }

    /// The blocks indented, a run as one line of its segments, each prefixed with
    /// its element when that is not the block's own.
    pub fn dump(&self) -> String {
        let mut out = String::new();
        self.dump_into(0, &mut out);
        out
    }

    fn dump_into(&self, depth: usize, out: &mut String) {
        let _ = writeln!(out, "{}{}", "  ".repeat(depth), label(self.node));
        for content in &self.children {
            match content {
                Content::Block(block) => block.dump_into(depth + 1, out),
                Content::Run(run) => {
                    let segments: Vec<_> = run
                        .iter()
                        .map(|s| match s.node == self.node {
                            true => format!("{:?}", s.text),
                            false => format!("{}{:?}", label(s.node), s.text),
                        })
                        .collect();
                    let _ = writeln!(out, "{}{}", "  ".repeat(depth + 1), segments.join(" "));
                }
            }
        }
    }
}

/// Add the content of `node` to `children`: text to the last run, child blocks as
/// blocks, inline elements by their content.
fn flow<'a, 'input>(
    node: Node<'a, 'input>,
    styles: &'a Styles,
    children: &mut Vec<Content<'a, 'input>>,
) {
    for child in node.children() {
        if let Some(text) = child.text().filter(|_| child.is_text()) {
            let segment = Segment {
                node,
                text: text.to_string(),
            };
            match children.last_mut() {
                Some(Content::Run(run)) => run.push(segment),
                _ => children.push(Content::Run(vec![segment])),
            }
        } else if child.is_element() {
            match styles.get(child).display {
                Display::None => {}
                Display::Inline => flow(child, styles, children),
                Display::Block => children.push(Content::Block(Block::new(child, styles))),
            }
        }
    }
}

fn collapse<'a, 'input>(run: Vec<Segment<'a, 'input>>) -> Vec<Segment<'a, 'input>> {
    let mut after_space = true;
    let mut run: Vec<_> = run
        .into_iter()
        .map(|segment| {
            let mut text = String::with_capacity(segment.text.len());
            for c in segment.text.chars() {
                if matches!(c, ' ' | '\t' | '\n' | '\r') {
                    if !after_space {
                        text.push(' ');
                    }
                    after_space = true;
                } else {
                    text.push(c);
                    after_space = false;
                }
            }
            Segment { text, ..segment }
        })
        .filter(|segment| !segment.text.is_empty())
        .collect();
    if let Some(last) = run.last_mut()
        && last.text.ends_with(' ')
    {
        last.text.pop();
        if last.text.is_empty() {
            run.pop();
        }
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/boxes", |document, styles| {
            Block::build(document, styles).dump()
        });
    }
}
