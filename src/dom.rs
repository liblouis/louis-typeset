//! Parsing the document into xmloxide's tree, which the stages read directly, and
//! the little xmloxide does not say the way the stages need it.
//!
//! After `parse` and `parse_html`, entity references are replaced by their content,
//! and adjacent text and CDATA are one `NodeKind::Text` node. After `parse_html`,
//! HTML elements are in the XHTML namespace, as the HTML standard's parser puts them. Note that xmloxide's
//! `descendants(id)` leaves out `id` itself, while `ancestors(id)` starts with it.

use xmloxide::parser::ParseOptions;
use xmloxide::tree::NodeKind;
use xmloxide::{Document, NodeId};

/// The namespace of `xml:lang`.
pub const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";

/// The namespace of HTML elements, in XHTML and, by the HTML standard, in HTML.
pub const NS_XHTML: &str = "http://www.w3.org/1999/xhtml";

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

/// Parse `html` as the HTML standard says, which repairs what is malformed rather
/// than fail.
pub fn parse_html(html: &str) -> Document {
    let mut document =
        xmloxide::html5::parse_html5(html).expect("xmloxide's HTML5 parser does not fail");
    in_xhtml_namespace(&mut document);
    join_text(&mut document);
    document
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

/// The language `element` itself declares: its `xml:lang`, or the `lang` of an
/// element in the XHTML namespace, as HTML has it.
pub fn lang(document: &Document, element: NodeId) -> Option<&str> {
    attribute(document, element, Some(NS_XML), "lang").or_else(|| {
        let html = document.node_namespace(element) == Some(NS_XHTML);
        attribute(document, element, None, "lang").filter(|_| html)
    })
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

/// Put the elements in no namespace into the XHTML namespace: xmloxide leaves HTML
/// elements without one, where the HTML standard's parser puts them in XHTML's. The
/// namespace cannot be changed in place, so each element is made again, with its
/// attributes, and its children moved over.
fn in_xhtml_namespace(document: &mut Document) {
    let elements: Vec<NodeId> = document
        .descendants(document.root())
        .filter(|&id| document.is_element(id) && document.node_namespace(id).is_none())
        .collect();
    for element in elements {
        let NodeKind::Element {
            name, attributes, ..
        } = document.node(element).kind.clone()
        else {
            continue;
        };
        let new = document.create_node(NodeKind::Element {
            name,
            prefix: None,
            namespace: Some(NS_XHTML.to_string()),
            attributes,
        });
        document.insert_before(element, new);
        let children: Vec<NodeId> = document.children(element).collect();
        for child in children {
            document.detach(child);
            document.append_child(new, child);
        }
        document.remove_node(element);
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
