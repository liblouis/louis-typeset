//! The box tree: blocks, and between them runs of inline segments.
//!
//! A run is a block's inline content up to its next child block: CSS's anonymous block
//! box. A block inside an inline element splits the run around it, and its text stays
//! with the inline element. Elements with `display: none` are left out. The root
//! element is a block whatever its `display`, as in CSS.
//!
//! The content of an element's `::before` and `::after` is a segment of its own at the
//! start and end of the element; with `display: block`, a block holding only that
//! segment; with `display: none`, nothing. A `::marker` is inline, before them.
//!
//! Generated content is text, references to the page of an element or to the volume,
//! and leaders.
//!
//! Elements with a `flow` are left out of the book; a named flow is a block of those
//! elements with that flow, in document order. Built for a volume, the child blocks of
//! an element with `-louis-references: volume` are left out if they have references to
//! pages and none to a page of that volume.
//!
//! An element that sets named strings (`string-set`) or that a reference points to
//! leaves an anchor in the run where it starts, even with `display: none`, so that
//! later stages know the line and the page it is on.
//!
//! White space is collapsed as for `white-space: normal`: within a run, each sequence
//! of XML white space (also across segments) becomes one space, and a run neither
//! starts nor ends with one. Runs and segments left empty are dropped.

use roxmltree::{Document, Node};

use crate::css::PseudoElement;
use crate::css::PseudoElement as Pseudo;
use crate::style::{CounterStyle, Generated, Reference};

#[cfg(test)]
use crate::style::label;
use crate::style::{Display, Styles};

/// A block box: an element or a pseudo-element with `display: block`, or the root.
/// Its runs are `R`: the segments of text as built, and what later stages make of
/// them.
pub struct Block<'a, 'input, R = Run<'a, 'input>> {
    node: Node<'a, 'input>,
    pseudo: Option<PseudoElement>,
    children: Vec<Content<'a, 'input, R>>,
}

pub enum Content<'a, 'input, R> {
    Block(Block<'a, 'input, R>),
    Run(R),
}

pub type Run<'a, 'input> = Vec<Inline<'a, 'input>>;

/// What a run holds.
pub enum Inline<'a, 'input> {
    Text(Segment<'a, 'input>),
    /// A number that layout knows, in a counter style: a segment whose text layout
    /// fills in.
    Reference(Segment<'a, 'input>, Reference, CounterStyle),
    /// Braille cells repeated to fill the line.
    Leader(String),
    /// Where an element that sets named strings or that a reference points to starts.
    Anchor(Node<'a, 'input>),
}

impl<'a, 'input> Inline<'a, 'input> {
    /// The segment of text or of a reference, whose style says how to translate it.
    pub fn segment(&self) -> Option<&Segment<'a, 'input>> {
        match self {
            Inline::Text(segment) | Inline::Reference(segment, ..) => Some(segment),
            Inline::Leader(_) | Inline::Anchor(_) => None,
        }
    }
}

/// A piece of text and the element it is in, or the pseudo-element of that element
/// whose content it is: their style says how to translate it.
pub struct Segment<'a, 'input> {
    node: Node<'a, 'input>,
    pseudo: Option<PseudoElement>,
    text: String,
}

impl<'a, 'input> Segment<'a, 'input> {
    pub fn node(&self) -> Node<'a, 'input> {
        self.node
    }

    pub fn pseudo(&self) -> Option<PseudoElement> {
        self.pseudo
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

impl<'a, 'input, R> Block<'a, 'input, R> {
    pub fn node(&self) -> Node<'a, 'input> {
        self.node
    }

    /// The pseudo-element of `node()` the block is, if it is one.
    pub fn pseudo(&self) -> Option<PseudoElement> {
        self.pseudo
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
    pub fn map_runs<S>(&self, f: &impl Fn(&R) -> S) -> Block<'a, 'input, S> {
        let children = self
            .children
            .iter()
            .map(|content| match content {
                Content::Block(block) => Content::Block(block.map_runs(f)),
                Content::Run(run) => Content::Run(f(run)),
            })
            .collect();
        Block {
            node: self.node,
            pseudo: self.pseudo,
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
        let pseudo = self.pseudo.map_or("", crate::style::name);
        format!("{indent}{}{pseudo}\n", label(self.node)) + &children
    }
}

impl<'a, 'input> Block<'a, 'input> {
    pub fn build(document: &'a Document<'input>, styles: &'a Styles) -> Block<'a, 'input> {
        Block::new(document.root_element(), styles, &|_| true)
    }

    /// The named flow `name`, the root its block, for the volume whose pages
    /// `in_volume` says a target's id is on.
    pub fn build_flow(
        document: &'a Document<'input>,
        styles: &'a Styles,
        name: &str,
        in_volume: &dyn Fn(&str) -> bool,
    ) -> Block<'a, 'input> {
        let flowed = |node: Node| node.is_element() && styles.get(node).flow().is_some();
        let children = document
            .root_element()
            .descendants()
            .filter(|&node| flowed(node) && styles.get(node).flow() == Some(name))
            .filter(|node| !node.ancestors().skip(1).any(flowed))
            .filter(|&node| styles.get(node).display() != Display::None)
            .map(|node| Content::Block(Block::new(node, styles, in_volume)))
            .collect();
        Block::with_children(document.root_element(), None, children)
    }

    fn new(
        node: Node<'a, 'input>,
        styles: &'a Styles,
        in_volume: &dyn Fn(&str) -> bool,
    ) -> Block<'a, 'input> {
        let mut children = Vec::new();
        flow(node, styles, in_volume, &mut children);
        Block::with_children(node, None, children)
    }

    /// The block, its runs collapsed and the empty ones dropped.
    fn with_children(
        node: Node<'a, 'input>,
        pseudo: Option<PseudoElement>,
        children: Vec<Content<'a, 'input, Run<'a, 'input>>>,
    ) -> Block<'a, 'input> {
        let children = children
            .into_iter()
            .filter_map(|content| match content {
                Content::Run(run) => Some(collapse(run))
                    .filter(|run| !run.is_empty())
                    .map(Content::Run),
                block => Some(block),
            })
            .collect();
        Block {
            node,
            pseudo,
            children,
        }
    }

    #[cfg(test)]
    /// The tree, with each run as its segments, each prefixed with its element when
    /// that is not the block's own.
    pub fn dump_segments(&self) -> String {
        self.dump(&|block, run| {
            let segments: Vec<_> = run
                .iter()
                .map(|inline| match inline {
                    Inline::Text(s) => {
                        segment_label(block.node, block.pseudo, s.node, s.pseudo)
                            + &format!("{:?}", s.text)
                    }
                    Inline::Reference(s, reference, style) => {
                        let parts = [Generated::Reference(reference.clone(), *style)];
                        segment_label(block.node, block.pseudo, s.node, s.pseudo)
                            + &crate::style::show(&parts)
                    }
                    Inline::Leader(pattern) => format!("<leader {pattern}>"),
                    Inline::Anchor(node) => format!("<anchor {}>", label(*node)),
                })
                .collect();
            segments.join(" ")
        })
    }
}

#[cfg(test)]
/// The label of a segment's element or pseudo-element, empty when it is the block's
/// own.
pub fn segment_label(
    block: Node,
    block_pseudo: Option<PseudoElement>,
    segment: Node,
    pseudo: Option<PseudoElement>,
) -> String {
    if (segment, pseudo) == (block, block_pseudo) {
        String::new()
    } else {
        label(segment) + pseudo.map_or("", crate::style::name)
    }
}

/// The ids the generated content of `node` and its descendants refers to pages of.
fn references<'s>(node: Node, styles: &'s Styles) -> impl Iterator<Item = &'s str> {
    let pseudos = [Pseudo::Marker, Pseudo::Before, Pseudo::After];
    let elements: Vec<Node> = node.descendants().filter(Node::is_element).collect();
    elements
        .into_iter()
        .flat_map(move |element| pseudos.map(|pseudo| styles.pseudo(element, pseudo)))
        .flatten()
        .flat_map(|(_, parts)| parts)
        .filter_map(|part| match part {
            Generated::Reference(Reference::Page(id), _) => Some(id.as_str()),
            _ => None,
        })
}

/// Add `inline` to the last run of `children`, or as a new run.
fn push<'a, 'input>(
    children: &mut Vec<Content<'a, 'input, Run<'a, 'input>>>,
    inline: Inline<'a, 'input>,
) {
    match children.last_mut() {
        Some(Content::Run(run)) => run.push(inline),
        _ => children.push(Content::Run(vec![inline])),
    }
}

/// Add the content of `node` to `children`: text to the last run, child blocks as
/// blocks, inline elements by their content.
fn flow<'a, 'input>(
    node: Node<'a, 'input>,
    styles: &'a Styles,
    in_volume: &dyn Fn(&str) -> bool,
    children: &mut Vec<Content<'a, 'input, Run<'a, 'input>>>,
) {
    let generated = |pseudo, children: &mut Vec<_>| {
        let Some((style, parts)) = styles.pseudo(node, pseudo) else {
            return;
        };
        let segment = |text: &str| Segment {
            node,
            pseudo: Some(pseudo),
            text: text.to_string(),
        };
        let items = parts.iter().map(|part| match part {
            Generated::Text(text) => Inline::Text(segment(text)),
            Generated::Reference(reference, style) => {
                Inline::Reference(segment(""), reference.clone(), *style)
            }
            Generated::Leader(pattern) => Inline::Leader(pattern.clone()),
        });
        let display = match pseudo {
            PseudoElement::Marker => Display::Inline,
            _ => style.display(),
        };
        match display {
            Display::None => {}
            Display::Inline => items.for_each(|item| push(children, item)),
            Display::Block | Display::ListItem => {
                let run = vec![Content::Run(items.collect())];
                children.push(Content::Block(Block::with_children(
                    node,
                    Some(pseudo),
                    run,
                )));
            }
        }
    };
    let anchored = |node| !styles.strings(node).is_empty() || styles.target(node).is_some();
    // A child block of a contents list that refers to no page of the volume.
    let left_out = |child: Node| {
        let ids: Vec<&str> = references(child, styles).collect();
        styles.get(node).references_in_volume()
            && !ids.is_empty()
            && !ids.iter().any(|id| in_volume(id))
    };
    if anchored(node) {
        push(children, Inline::Anchor(node));
    }
    generated(PseudoElement::Marker, children);
    generated(PseudoElement::Before, children);
    for child in node.children() {
        if let Some(text) = child.text().filter(|_| child.is_text()) {
            push(
                children,
                Inline::Text(Segment {
                    node,
                    pseudo: None,
                    text: text.to_string(),
                }),
            );
        } else if child.is_element() && styles.get(child).flow().is_none() {
            match styles.get(child).display() {
                Display::None if anchored(child) => push(children, Inline::Anchor(child)),
                Display::None => {}
                Display::Inline => flow(child, styles, in_volume, children),
                Display::Block | Display::ListItem if left_out(child) => {}
                Display::Block | Display::ListItem => {
                    children.push(Content::Block(Block::new(child, styles, in_volume)))
                }
            }
        }
    }
    generated(PseudoElement::After, children);
}

fn collapse<'a, 'input>(run: Run<'a, 'input>) -> Run<'a, 'input> {
    let mut after_space = true;
    let mut run: Vec<_> = run
        .into_iter()
        .map(|inline| {
            let segment = match inline {
                Inline::Text(segment) => segment,
                // Visible content that does not end with a space.
                Inline::Reference(..) | Inline::Leader(_) => {
                    after_space = false;
                    return inline;
                }
                Inline::Anchor(_) => return inline,
            };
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
            Inline::Text(Segment { text, ..segment })
        })
        .filter(|inline| match inline {
            Inline::Text(segment) => !segment.text.is_empty(),
            _ => true,
        })
        .collect();
    // The last visible item, if it is text.
    if let Some(k) = run
        .iter()
        .rposition(|inline| !matches!(inline, Inline::Anchor(_)))
        && let Inline::Text(last) = &mut run[k]
        && last.text.ends_with(' ')
    {
        last.text.pop();
        if last.text.is_empty() {
            run.remove(k);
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
