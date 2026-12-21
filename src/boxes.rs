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
//! An element with `display: table-footer-group` is a block laid out after its
//! siblings, as DTBook has a table's `tfoot` before its `tbody`.
//!
//! Elements with a `flow` are left out of the book, but leave an anchor where they
//! would be, so that layout knows the volume they would be in; a named flow is a
//! block of those elements with that flow, in document order. Built for a volume, the child blocks of
//! an element with `-louis-references: volume` are left out if they have references to
//! pages and none to a page of that volume.
//!
//! An element that sets named strings (`string-set`) or that a reference points to
//! leaves an anchor in the run where it starts, even with `display: none`, so that
//! later stages know the line and the page it is on.
//!
//! White space is collapsed as for `white-space: normal`: within a run, each sequence
//! of XML white space and braille spaces (U+2800, as Braille CSS has it; also across
//! segments) becomes one space, and a run neither
//! starts nor ends with one. With `white-space: pre-line`, a newline is a forced line
//! break instead, with the spaces around it removed; a run does not end with one. With
//! `white-space: pre-wrap`, a newline is a forced line break too, and white space is
//! not collapsed: each space or tab is a space, kept also at the start of a run or of
//! a line. Runs and segments left empty are dropped.

use xmloxide::{Document, NodeId};

/// White space too, as Braille CSS has it: a space.
const BRAILLE_SPACE: char = '\u{2800}';

use crate::dom;

use crate::css::PseudoElement;
use crate::css::PseudoElement as Pseudo;
use crate::style::{CounterStyle, Generated, Reference};

#[cfg(test)]
use crate::style::label;
use crate::style::{Display, Styles, WhiteSpace};

/// A block box: an element or a pseudo-element with `display: block`, or the root.
/// Its runs are `R`: the segments of text as built, and what later stages make of
/// them.
pub struct Block<R = Run> {
    node: NodeId,
    pseudo: Option<PseudoElement>,
    children: Vec<Content<R>>,
}

pub enum Content<R> {
    Block(Block<R>),
    Run(R),
}

pub type Run = Vec<Inline>;

/// What a run holds.
pub enum Inline {
    Text(Segment),
    /// A number that layout knows, in a counter style: a segment whose text layout
    /// fills in.
    Reference(Segment, Reference, CounterStyle),
    /// Braille cells repeated to fill the line.
    Leader(String),
    /// Where an element that sets named strings or that a reference points to starts.
    Anchor(NodeId),
    /// A forced line break.
    Break,
}

impl Inline {
    /// The segment of text or of a reference, whose style says how to translate it.
    pub fn segment(&self) -> Option<&Segment> {
        match self {
            Inline::Text(segment) | Inline::Reference(segment, ..) => Some(segment),
            Inline::Leader(_) | Inline::Anchor(_) | Inline::Break => None,
        }
    }
}

/// A piece of text and the element it is in, or the pseudo-element of that element
/// whose content it is: their style says how to translate it.
pub struct Segment {
    node: NodeId,
    pseudo: Option<PseudoElement>,
    text: String,
}

impl Segment {
    pub fn node(&self) -> NodeId {
        self.node
    }

    pub fn pseudo(&self) -> Option<PseudoElement> {
        self.pseudo
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

impl<R> Block<R> {
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// The pseudo-element of `node()` the block is, if it is one.
    pub fn pseudo(&self) -> Option<PseudoElement> {
        self.pseudo
    }

    pub fn children(&self) -> &[Content<R>] {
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
    pub fn map_runs<S>(&self, f: &impl Fn(&R) -> S) -> Block<S> {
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
    pub fn dump(&self, document: &Document, run: &impl Fn(&Block<R>, &R) -> String) -> String {
        self.dump_at(document, 0, run)
    }

    #[cfg(test)]
    fn dump_at(
        &self,
        document: &Document,
        depth: usize,
        run: &impl Fn(&Block<R>, &R) -> String,
    ) -> String {
        let indent = "  ".repeat(depth);
        let children: String = self
            .children
            .iter()
            .map(|content| match content {
                Content::Block(block) => block.dump_at(document, depth + 1, run),
                Content::Run(r) => format!("{indent}  {}\n", run(self, r)),
            })
            .collect();
        let pseudo = self.pseudo.map_or("", crate::style::name);
        format!("{indent}{}{pseudo}\n", label(document, self.node)) + &children
    }
}

impl Block {
    pub fn build(document: &Document, styles: &Styles) -> Block {
        Block::new(document, dom::root_element(document), styles, &|_| true)
    }

    /// The named flow `name`, the root its block, of the elements `include` keeps, for
    /// the volume whose pages `in_volume` says a target's id is on.
    pub fn build_flow(
        document: &Document,
        styles: &Styles,
        name: &str,
        include: &dyn Fn(NodeId) -> bool,
        in_volume: &dyn Fn(&str) -> bool,
    ) -> Block {
        let in_flow = |node: NodeId| document.is_element(node) && styles.get(node).flow().is_some();
        let root = dom::root_element(document);
        let children = std::iter::once(root)
            .chain(document.descendants(root))
            .filter(|&node| in_flow(node) && styles.get(node).flow() == Some(name))
            .filter(|&node| !document.ancestors(node).skip(1).any(in_flow))
            .filter(|&node| styles.get(node).display() != Display::None)
            .filter(|&node| include(node))
            .map(|node| Content::Block(Block::new(document, node, styles, in_volume)))
            .collect();
        Block::with_children(root, None, children, styles)
    }

    fn new(
        document: &Document,
        node: NodeId,
        styles: &Styles,
        in_volume: &dyn Fn(&str) -> bool,
    ) -> Block {
        let mut children = Vec::new();
        flow(document, node, styles, in_volume, &mut children);
        Block::with_children(node, None, children, styles)
    }

    /// The block, its runs collapsed and the empty ones dropped.
    fn with_children(
        node: NodeId,
        pseudo: Option<PseudoElement>,
        children: Vec<Content<Run>>,
        styles: &Styles,
    ) -> Block {
        let children = children
            .into_iter()
            .filter_map(|content| match content {
                Content::Run(run) => Some(collapse(run, styles))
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
    pub fn dump_segments(&self, document: &Document) -> String {
        self.dump(document, &|block, run| {
            let segments: Vec<_> = run
                .iter()
                .map(|inline| match inline {
                    Inline::Text(s) => {
                        segment_label(document, block.node, block.pseudo, s.node, s.pseudo)
                            + &format!("{:?}", s.text)
                    }
                    Inline::Reference(s, reference, style) => {
                        let parts = [Generated::Reference(reference.clone(), *style)];
                        segment_label(document, block.node, block.pseudo, s.node, s.pseudo)
                            + &crate::style::show(&parts)
                    }
                    Inline::Leader(pattern) => format!("<leader {pattern}>"),
                    Inline::Anchor(node) => format!("<anchor {}>", label(document, *node)),
                    Inline::Break => "<break>".to_string(),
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
    document: &Document,
    block: NodeId,
    block_pseudo: Option<PseudoElement>,
    segment: NodeId,
    pseudo: Option<PseudoElement>,
) -> String {
    if (segment, pseudo) == (block, block_pseudo) {
        String::new()
    } else {
        label(document, segment) + pseudo.map_or("", crate::style::name)
    }
}

/// The ids the generated content of `node` and its descendants refers to pages of.
fn references<'s>(
    document: &Document,
    node: NodeId,
    styles: &'s Styles,
) -> impl Iterator<Item = &'s str> {
    let pseudos = [Pseudo::Marker, Pseudo::Before, Pseudo::After];
    let elements: Vec<NodeId> = std::iter::once(node)
        .chain(document.descendants(node))
        .filter(|&n| document.is_element(n))
        .collect();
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
fn push(children: &mut Vec<Content<Run>>, inline: Inline) {
    match children.last_mut() {
        Some(Content::Run(run)) => run.push(inline),
        _ => children.push(Content::Run(vec![inline])),
    }
}

/// Add the content of `node` to `children`: text to the last run, child blocks as
/// blocks, inline elements by their content.
fn flow(
    document: &Document,
    node: NodeId,
    styles: &Styles,
    in_volume: &dyn Fn(&str) -> bool,
    children: &mut Vec<Content<Run>>,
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
            Display::Block | Display::ListItem | Display::TableFooterGroup => {
                let run = vec![Content::Run(items.collect())];
                children.push(Content::Block(Block::with_children(
                    node,
                    Some(pseudo),
                    run,
                    styles,
                )));
            }
        }
    };
    let anchored = |node: NodeId| !styles.strings(node).is_empty() || styles.target(node).is_some();
    // A child block of a contents list that refers to no page of the volume.
    let left_out = |child: NodeId| {
        let ids: Vec<&str> = references(document, child, styles).collect();
        styles.get(node).references_in_volume()
            && !ids.is_empty()
            && !ids.iter().any(|id| in_volume(id))
    };
    if anchored(node) {
        push(children, Inline::Anchor(node));
    }
    generated(PseudoElement::Marker, children);
    generated(PseudoElement::Before, children);
    let footer = |child: NodeId| {
        document.is_element(child) && styles.get(child).display() == Display::TableFooterGroup
    };
    let mut content: Vec<NodeId> = document.children(node).collect();
    // Stable, so that only footers move.
    content.sort_by_key(|&child| footer(child));
    for child in content {
        if let Some(text) = dom::text(document, child) {
            push(
                children,
                Inline::Text(Segment {
                    node,
                    pseudo: None,
                    text: text.to_string(),
                }),
            );
        } else if document.is_element(child) && styles.get(child).flow().is_some() {
            // where it would be, for `flow(name, volume)`
            push(children, Inline::Anchor(child));
        } else if document.is_element(child) {
            match styles.get(child).display() {
                Display::None if anchored(child) => push(children, Inline::Anchor(child)),
                Display::None => {}
                Display::Inline => flow(document, child, styles, in_volume, children),
                Display::Block | Display::ListItem | Display::TableFooterGroup
                    if left_out(child) => {}
                Display::Block | Display::ListItem | Display::TableFooterGroup => children.push(
                    Content::Block(Block::new(document, child, styles, in_volume)),
                ),
            }
        }
    }
    generated(PseudoElement::After, children);
}

/// `run` with its white space collapsed, but where it is `pre-wrap`, and its newlines
/// made forced line breaks where it is `pre-line` or `pre-wrap`.
fn collapse(run: Run, styles: &Styles) -> Run {
    let mut after_space = true;
    let mut collapsed: Run = Vec::with_capacity(run.len());
    for inline in run {
        let segment = match inline {
            Inline::Text(segment) => segment,
            // Visible content that does not end with a space.
            Inline::Reference(..) | Inline::Leader(_) => {
                after_space = false;
                collapsed.push(inline);
                continue;
            }
            Inline::Anchor(_) | Inline::Break => {
                collapsed.push(inline);
                continue;
            }
        };
        let white_space = styles.of(segment.node, segment.pseudo).white_space();
        // `pre` keeps white space as `pre-wrap` does; `nowrap` collapses it as `normal`
        let pre_wrap = matches!(white_space, WhiteSpace::PreWrap | WhiteSpace::Pre);
        let pre_line = white_space == WhiteSpace::PreLine;
        let mut text = String::with_capacity(segment.text.len());
        for c in segment.text.chars() {
            if pre_wrap && c == '\n' {
                if !text.is_empty() {
                    collapsed.push(Inline::Text(Segment {
                        node: segment.node,
                        pseudo: segment.pseudo,
                        text: std::mem::take(&mut text),
                    }));
                }
                collapsed.push(Inline::Break);
                after_space = true;
            } else if pre_wrap && matches!(c, ' ' | '\t' | BRAILLE_SPACE) {
                text.push(' ');
                after_space = true;
            } else if c == '\n' && pre_line {
                if text.ends_with(' ') {
                    text.pop();
                } else if text.is_empty() {
                    trim_end(&mut collapsed);
                }
                if !text.is_empty() {
                    collapsed.push(Inline::Text(Segment {
                        node: segment.node,
                        pseudo: segment.pseudo,
                        text: std::mem::take(&mut text),
                    }));
                }
                collapsed.push(Inline::Break);
                after_space = true;
            } else if matches!(c, ' ' | '\t' | '\n' | '\r' | BRAILLE_SPACE) {
                if !after_space {
                    text.push(' ');
                }
                after_space = true;
            } else {
                text.push(c);
                after_space = false;
            }
        }
        if !text.is_empty() {
            collapsed.push(Inline::Text(Segment { text, ..segment }));
        }
    }
    // A run does not end with a forced line break, nor with a space.
    loop {
        trim_end(&mut collapsed);
        match collapsed
            .iter()
            .rposition(|inline| !matches!(inline, Inline::Anchor(_)))
        {
            Some(k) if matches!(collapsed[k], Inline::Break) => collapsed.remove(k),
            _ => break,
        };
    }
    collapsed
}

/// Remove the spaces that end the last visible item of `run`, if it is text, and the
/// item if it was only spaces, and so on.
fn trim_end(run: &mut Run) {
    while let Some(k) = run
        .iter()
        .rposition(|inline| !matches!(inline, Inline::Anchor(_)))
        && let Inline::Text(last) = &mut run[k]
        && last.text.ends_with(' ')
    {
        last.text.truncate(last.text.trim_end_matches(' ').len());
        if last.text.is_empty() {
            run.remove(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/boxes", |_, document, styles, _| {
            Block::build(document, styles).dump_segments(document)
        });
    }
}
