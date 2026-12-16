//! Parsing the document into xmloxide's tree, which the stages read directly, and
//! the little xmloxide does not say the way the stages need it.
//!
//! After `parse`, entity references are replaced by their content, and adjacent
//! text and CDATA are one `NodeKind::Text` node. Note that xmloxide's
//! `descendants(id)` leaves out `id` itself, while `ancestors(id)` starts with it.

use xmloxide::parser::ParseOptions;
use xmloxide::tree::NodeKind;
use xmloxide::{Document, NodeId};

/// The namespace of `xml:lang`.
pub const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";

/// The namespace of DTBook.
pub const NS_DTBOOK: &str = "http://www.daisy.org/z3986/2005/dtbook/";

/// Parse `xml`; the error says where it went wrong.
pub fn parse(xml: &str) -> Result<Document, String> {
    // Default attributes from a DTD are not added: the stages see what the
    // document says.
    let options = ParseOptions {
        dtd_attributes: false,
        ..ParseOptions::default()
    };
    let mut document =
        Document::parse_str_with_options(xml, &options).map_err(|e| e.to_string())?;
    expand_entities(&mut document);
    join_text(&mut document);
    Ok(document)
}

/// The root element of a parsed document.
pub fn root_element(document: &Document) -> NodeId {
    document
        .root_element()
        .expect("a parsed document has a root element")
}

/// The text of a text node.
pub fn text(document: &Document, node: NodeId) -> Option<&str> {
    match &document.node(node).kind {
        NodeKind::Text { content } => Some(content),
        _ => None,
    }
}

/// The value of the attribute `name` in the namespace `namespace` (`None`: in no
/// namespace). xmloxide's own `attribute` goes by the local name alone, so it
/// would take `xml:lang` for `lang`.
pub fn attribute<'d>(
    document: &'d Document,
    element: NodeId,
    namespace: Option<&str>,
    name: &str,
) -> Option<&'d str> {
    document
        .attributes(element)
        .iter()
        .find(|a| a.name == name && a.namespace.as_deref() == namespace)
        .map(|a| a.value.as_str())
}

/// Put the content of each entity reference in its place: xmloxide keeps a
/// reference as a node with its replacement below it.
fn expand_entities(document: &mut Document) {
    let references: Vec<NodeId> = document
        .descendants(document.root())
        .filter(|&id| matches!(document.node(id).kind, NodeKind::EntityRef { .. }))
        .collect();
    for reference in references {
        let content: Vec<NodeId> = document.children(reference).collect();
        for node in content {
            document.detach(node);
            document.insert_before(reference, node);
        }
        document.remove_node(reference);
    }
}

/// Join each run of adjacent text and CDATA into one text node.
fn join_text(document: &mut Document) {
    let content = |document: &Document, id: NodeId| match &document.node(id).kind {
        NodeKind::Text { content } | NodeKind::CData { content } => Some(content.clone()),
        _ => None,
    };
    let nodes: Vec<NodeId> = document.descendants(document.root()).collect();
    for node in nodes {
        // a node joined into the one before it has been taken out
        if document.parent(node).is_none() || content(document, node).is_none() {
            continue;
        }
        // one text node in place of the run, whatever kind it starts with
        let mut joined = String::new();
        let mut next = Some(node);
        while let Some(id) = next {
            let Some(text) = content(document, id) else {
                break;
            };
            joined.push_str(&text);
            next = document.next_sibling(id);
        }
        let text = document.create_text(&joined);
        document.insert_before(node, text);
        let mut id = Some(node);
        while id != next {
            let current = id.expect("the run ends before `next`");
            id = document.next_sibling(current);
            document.remove_node(current);
        }
    }
}
