//! Contents lists generated from the headings (ADR-0002): each `@-louis-contents`
//! rule adds a list to the document before the cascade, so that ordinary rules style
//! it and flows place it.
//!
//! ```css
//! @-louis-contents volume-toc { headings: h1, h2 }
//! ```
//!
//! adds, as the first child of the root element and in its namespace,
//!
//! ```xml
//! <ol id="volume-toc"><li><a href="#c1">Chapter</a><ol><li>…</li></ol></li></ol>
//! ```
//!
//! with `list` for `ol` in DTBook. A heading's level is the place of the first
//! selector in `headings` that it matches; it is nested under the nearest heading
//! before it of a lower level. A link's content is a copy of the heading's, without
//! `id`s. A heading without an `id` gets one that no element has.

use std::collections::BTreeSet;

use selectors::parser::Selector;
use xmloxide::tree::NodeKind;
use xmloxide::{Document, NodeId};

use crate::css::{self, Impl, PageRule};
use crate::dom;

/// One `@-louis-contents` rule.
pub struct Contents {
    /// The list's `id`.
    id: String,
    /// One selector per level, level 1 first.
    headings: Vec<Selector<Impl>>,
}

/// The contents lists the `@-louis-contents` rules ask for, in source order, with a
/// warning for everything not supported.
pub fn from_rules(rules: &[PageRule]) -> (Vec<Contents>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut lists = Vec::new();
    for rule in rules.iter().filter(|rule| rule.name() == "-louis-contents") {
        let id = rule.prelude();
        if id.is_empty() || id.contains(char::is_whitespace) {
            let rule = format!("@-louis-contents {id}");
            warnings.push(format!("{}: needs one id", rule.trim_end()));
            continue;
        }
        let mut headings = None;
        for d in rule.declarations() {
            match (d.name(), css::parse_selectors(d.value(), rule.namespaces())) {
                ("headings", Some(selectors))
                    if selectors.iter().all(|s| s.pseudo_element().is_none()) =>
                {
                    headings = Some(selectors)
                }
                _ => warnings.push(format!(
                    "@-louis-contents {id}: unsupported declaration {}: {}",
                    d.name(),
                    d.value()
                )),
            }
        }
        for (name, _) in rule.at_rules() {
            warnings.push(format!("@-louis-contents {id}: @{name} is not supported"));
        }
        match headings {
            Some(headings) => lists.push(Contents {
                id: id.to_string(),
                headings,
            }),
            None => warnings.push(format!("@-louis-contents {id}: no headings")),
        }
    }
    (lists, warnings)
}

/// `document` with the lists of `contents` added, first in the root element in the
/// order of `contents`, and an `id` on each heading that had none; with a warning
/// for each list whose `id` an element already has, which is left out.
pub fn generate(mut document: Document, contents: &[Contents]) -> (Document, Vec<String>) {
    let mut warnings = Vec::new();
    let root = dom::root_element(&document);
    let mut ids: BTreeSet<String> = elements(&document, root)
        .filter_map(|e| dom::attribute(&document, e, None, "id"))
        .map(str::to_string)
        .collect();
    let mut lists = Vec::new();
    for list in contents {
        if !ids.insert(list.id.clone()) {
            warnings.push(format!(
                "@-louis-contents {}: an element has that id already, so no list is made",
                list.id
            ));
            continue;
        }
        let headings: Vec<(usize, NodeId)> = elements(&document, root)
            .filter_map(|e| Some((level(&document, e, &list.headings)?, e)))
            .collect();
        let made = make_list(&mut document, &headings, &mut ids);
        document.set_attribute(made, "id", &list.id);
        lists.push(made);
    }
    for list in lists.into_iter().rev() {
        document.prepend_child(root, list);
    }
    (document, warnings)
}

/// The elements of the tree of `root`, `root` first, in document order.
fn elements(document: &Document, root: NodeId) -> impl Iterator<Item = NodeId> + '_ {
    std::iter::once(root)
        .chain(document.descendants(root))
        .filter(|&node| document.is_element(node))
}

/// The level of `element`, from 1, if it is a heading.
fn level(document: &Document, element: NodeId, headings: &[Selector<Impl>]) -> Option<usize> {
    let matching = headings
        .iter()
        .position(|s| css::matches(s, document, element))?;
    Some(matching + 1)
}

/// A list of `headings` (level, element), nested by level and not yet in the tree,
/// giving each heading without an `id` one not in `ids`.
fn make_list(
    document: &mut Document,
    headings: &[(usize, NodeId)],
    ids: &mut BTreeSet<String>,
) -> NodeId {
    let root = dom::root_element(document);
    // DTBook: its namespace, or a `dtbook` root in none, as some files have.
    let dtbook = match document.node_namespace(root) {
        Some(namespace) => namespace == dom::NS_DTBOOK,
        None => document.node_name(root) == Some("dtbook"),
    };
    let list_name = if dtbook { "list" } else { "ol" };
    let new = |document: &mut Document, name: &str| {
        let (namespace, prefix) = match &document.node(root).kind {
            NodeKind::Element {
                namespace, prefix, ..
            } => (namespace.clone(), prefix.clone()),
            _ => (None, None),
        };
        document.create_node(NodeKind::Element {
            name: name.to_string(),
            prefix,
            namespace,
            attributes: Vec::new(),
        })
    };
    let top = new(document, list_name);
    // The entries open above the next one: their level and `li`.
    let mut open: Vec<(usize, NodeId)> = Vec::new();
    for &(level, heading) in headings {
        while open.last().is_some_and(|&(l, _)| l >= level) {
            open.pop();
        }
        let parent = match open.last() {
            None => top,
            Some(&(_, li)) => match document.last_child(li) {
                Some(list) if document.node_name(list) == Some(list_name) => list,
                _ => {
                    let list = new(document, list_name);
                    document.append_child(li, list);
                    list
                }
            },
        };
        let li = new(document, "li");
        let a = new(document, "a");
        let id = heading_id(document, heading, ids);
        document.set_attribute(a, "href", &format!("#{id}"));
        let content: Vec<NodeId> = document.children(heading).collect();
        for node in content {
            let copy = document.clone_node(node, true);
            let copied: Vec<NodeId> = elements(document, copy).collect();
            for element in copied {
                document.remove_attribute(element, "id");
            }
            document.append_child(a, copy);
        }
        document.append_child(li, a);
        document.append_child(parent, li);
        open.push((level, li));
    }
    top
}

/// The `id` of `heading`, given one not in `ids` if it has none.
fn heading_id(document: &mut Document, heading: NodeId, ids: &mut BTreeSet<String>) -> String {
    if let Some(id) = dom::attribute(document, heading, None, "id") {
        return id.to_string();
    }
    let id = (1..)
        .map(|n| format!("h_{n}"))
        .find(|id| !ids.contains(id))
        .expect("an unused id");
    ids.insert(id.clone());
    document.set_attribute(heading, "id", &id);
    id
}

#[cfg(test)]
mod tests {
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/contents", |_, document, _, _| {
            xmloxide::serial::serialize(document)
        });
    }
}
