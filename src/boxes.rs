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

use roxmltree::{Document, Node};

#[cfg(test)]
use crate::style::label;
use crate::style::{Display, Styles};

/// A block box: an element with `display: block`, or the root. Its runs are `R`: the
/// segments of text as built, and what later stages make of them.
pub struct Block<'a, 'input, R = Run<'a, 'input>> {
    node: Node<'a, 'input>,
    children: Vec<Content<'a, 'input, R>>,
}

pub enum Content<'a, 'input, R> {
    Block(Block<'a, 'input, R>),
    Run(R),
}

pub type Run<'a, 'input> = Vec<Segment<'a, 'input>>;

/// A piece of text and the element it is in, whose style says how to translate it.
pub struct Segment<'a, 'input> {
    node: Node<'a, 'input>,
    text: String,
}

impl<'a, 'input> Segment<'a, 'input> {
    pub fn node(&self) -> Node<'a, 'input> {
        self.node
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

impl<'a, 'input, R> Block<'a, 'input, R> {
    pub fn node(&self) -> Node<'a, 'input> {
        self.node
    }

    pub fn children(&self) -> &[Content<'a, 'input, R>] {
        &self.children
    }

    /// The runs of the tree, in document order.
    pub fn runs(&self) -> Box<dyn Iterator<Item = &R> + '_> {
        Box::new(self.children.iter().flat_map(|content| match content {
            Content::Block(block) => block.runs(),
            Content::Run(run) => Box::new(std::iter::once(run)),
        }))
    }

    /// The same tree with every run replaced by `f` of it.
    pub fn map_runs<S>(self, f: &impl Fn(R) -> S) -> Block<'a, 'input, S> {
        let children = self
            .children
            .into_iter()
            .map(|content| match content {
                Content::Block(block) => Content::Block(block.map_runs(f)),
                Content::Run(run) => Content::Run(f(run)),
            })
            .collect();
        Block {
            node: self.node,
            children,
        }
    }

    #[cfg(test)]
    /// The blocks indented, each run as one line, as `run` writes it.
    pub fn dump(&self, run: &impl Fn(&Block<'a, 'input, R>, &R) -> String) -> String {
        self.dump_at(0, run)
    }

    #[cfg(test)]
    fn dump_at(&self, depth: usize, run: &impl Fn(&Block<'a, 'input, R>, &R) -> String) -> String {
        let indent = "  ".repeat(depth);
        let children: String = self
            .children
            .iter()
            .map(|content| match content {
                Content::Block(block) => block.dump_at(depth + 1, run),
                Content::Run(r) => format!("{indent}  {}\n", run(self, r)),
            })
            .collect();
        format!("{indent}{}\n", label(self.node)) + &children
    }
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

    #[cfg(test)]
    /// The tree, with each run as its segments, each prefixed with its element when
    /// that is not the block's own.
    pub fn dump_segments(&self) -> String {
        self.dump(&|block, run| {
            let segments: Vec<_> = run
                .iter()
                .map(|s| segment_label(block.node, s.node) + &format!("{:?}", s.text))
                .collect();
            segments.join(" ")
        })
    }
}

#[cfg(test)]
/// The label of a segment's element, empty when it is the block's own.
pub fn segment_label(block: Node, segment: Node) -> String {
    if segment == block {
        String::new()
    } else {
        label(segment)
    }
}

/// Add the content of `node` to `children`: text to the last run, child blocks as
/// blocks, inline elements by their content.
fn flow<'a, 'input>(
    node: Node<'a, 'input>,
    styles: &'a Styles,
    children: &mut Vec<Content<'a, 'input, Run<'a, 'input>>>,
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
            match styles.get(child).display() {
                Display::None => {}
                Display::Inline => flow(child, styles, children),
                Display::Block => children.push(Content::Block(Block::new(child, styles))),
            }
        }
    }
}

fn collapse<'a, 'input>(run: Run<'a, 'input>) -> Run<'a, 'input> {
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
        crate::fixtures::run("tests/boxes", |_, document, styles| {
            Block::build(document, styles).dump_segments()
        });
    }
}
