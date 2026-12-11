//! The cascade: a computed style for every element of a document.
//!
//! The stylesheet is parsed once into typed declarations; a declaration with an unknown
//! property or a value out of the supported subset gives a warning and is dropped, as
//! CSS drops invalid declarations. Rules apply in the order simplecss leaves them, by
//! specificity and then source order, normal declarations before `!important` ones, so
//! the last one applied wins.

use std::collections::HashMap;
use std::fmt::Write;

use roxmltree::{Document, Node, NodeId};
use simplecss::{AttributeOperator, Element, PseudoClass, Selector};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    #[default]
    Inline,
    Block,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
}

/// The computed style of an element. Lengths are in cells horizontally and lines
/// vertically.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style {
    pub display: Display,
    pub margin_top: u32,
    pub margin_bottom: u32,
    pub margin_left: u32,
    pub margin_right: u32,
    /// Inherited.
    pub text_indent: i32,
    /// Inherited.
    pub text_align: TextAlign,
    pub page_break_before: bool,
    pub page_break_after: bool,
    /// Emphasis classes of the table, such as `italic`, as written in the stylesheet;
    /// empty for `auto`. Inherited cumulatively, as braille CSS specifies: an element's
    /// own keywords, then its parent's, without duplicates.
    pub text_transform: Vec<String>,
}

impl Style {
    /// The style an element starts from: the inherited properties of its parent, the
    /// initial values of the others.
    fn inherit(parent: &Style) -> Style {
        Style {
            text_indent: parent.text_indent,
            text_align: parent.text_align,
            ..Style::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Declaration {
    Display(Display),
    MarginTop(u32),
    MarginBottom(u32),
    MarginLeft(u32),
    MarginRight(u32),
    TextIndent(i32),
    TextAlign(TextAlign),
    PageBreakBefore(bool),
    PageBreakAfter(bool),
    TextTransform(Vec<String>),
}

impl Declaration {
    fn parse(name: &str, value: &str) -> Option<Declaration> {
        let page_break = |value| match value {
            "always" => Some(true),
            "auto" => Some(false),
            _ => None,
        };
        Some(match name {
            "display" => Declaration::Display(match value {
                "inline" => Display::Inline,
                "block" => Display::Block,
                "none" => Display::None,
                _ => return None,
            }),
            "margin-top" => Declaration::MarginTop(value.parse().ok()?),
            "margin-bottom" => Declaration::MarginBottom(value.parse().ok()?),
            "margin-left" => Declaration::MarginLeft(value.parse().ok()?),
            "margin-right" => Declaration::MarginRight(value.parse().ok()?),
            "text-indent" => Declaration::TextIndent(value.parse().ok()?),
            "text-align" => Declaration::TextAlign(match value {
                "left" => TextAlign::Left,
                "center" => TextAlign::Center,
                _ => return None,
            }),
            "page-break-before" => Declaration::PageBreakBefore(page_break(value)?),
            "page-break-after" => Declaration::PageBreakAfter(page_break(value)?),
            // `none` (the text is braille already) is not supported
            "text-transform" => Declaration::TextTransform(match value {
                "auto" => Vec::new(),
                "none" => return None,
                _ => value.split_whitespace().map(String::from).collect(),
            }),
            _ => return None,
        })
    }

    fn apply(&self, style: &mut Style) {
        match self.clone() {
            Declaration::Display(v) => style.display = v,
            Declaration::MarginTop(v) => style.margin_top = v,
            Declaration::MarginBottom(v) => style.margin_bottom = v,
            Declaration::MarginLeft(v) => style.margin_left = v,
            Declaration::MarginRight(v) => style.margin_right = v,
            Declaration::TextIndent(v) => style.text_indent = v,
            Declaration::TextAlign(v) => style.text_align = v,
            Declaration::PageBreakBefore(v) => style.page_break_before = v,
            Declaration::PageBreakAfter(v) => style.page_break_after = v,
            Declaration::TextTransform(v) => style.text_transform = v,
        }
    }
}

struct Rule<'a> {
    selector: Selector<'a>,
    declarations: Vec<(Declaration, bool)>,
}

/// A parsed stylesheet, its rules ordered by specificity and then source order.
pub struct Stylesheet<'a> {
    rules: Vec<Rule<'a>>,
}

impl<'a> Stylesheet<'a> {
    /// Parse `css`, with a warning for every declaration that is dropped.
    pub fn parse(css: &'a str) -> (Stylesheet<'a>, Vec<String>) {
        let mut warnings = Vec::new();
        let rules = simplecss::StyleSheet::parse(css)
            .rules
            .into_iter()
            .map(|rule| {
                let declarations = rule
                    .declarations
                    .iter()
                    .filter_map(|d| match Declaration::parse(d.name, d.value) {
                        Some(declaration) => Some((declaration, d.important)),
                        None => {
                            warnings.push(format!(
                                "{}: unsupported declaration {}: {}",
                                rule.selector, d.name, d.value
                            ));
                            None
                        }
                    })
                    .collect();
                Rule {
                    selector: rule.selector,
                    declarations,
                }
            })
            .collect();
        (Stylesheet { rules }, warnings)
    }

    fn compute(&self, element: Node, parent: &Style) -> Style {
        let matching: Vec<_> = self
            .rules
            .iter()
            .filter(|rule| rule.selector.matches(&XmlElement(element)))
            .flat_map(|rule| &rule.declarations)
            .collect();
        let mut style = Style::inherit(parent);
        for important in [false, true] {
            for (declaration, _) in matching.iter().filter(|(_, i)| *i == important) {
                declaration.apply(&mut style);
            }
        }
        for keyword in &parent.text_transform {
            if !style.text_transform.contains(keyword) {
                style.text_transform.push(keyword.clone());
            }
        }
        style
    }
}

/// The computed style of every element of a document.
pub struct Styles(HashMap<NodeId, Style>);

impl Styles {
    pub fn compute(document: &Document, stylesheet: &Stylesheet) -> Styles {
        fn walk(node: Node, parent: &Style, stylesheet: &Stylesheet, styles: &mut Styles) {
            let style = stylesheet.compute(node, parent);
            for child in node.children().filter(Node::is_element) {
                walk(child, &style, stylesheet, styles);
            }
            styles.0.insert(node.id(), style);
        }
        let mut styles = Styles(HashMap::new());
        walk(document.root_element(), &Style::default(), stylesheet, &mut styles);
        styles
    }

    pub fn get(&self, element: Node) -> &Style {
        &self.0[&element.id()]
    }

    /// The elements with the computed values that differ from the initial ones, and
    /// text collapsed and shortened, one per line. Below `display: none` only the
    /// element itself.
    pub fn dump(&self, document: &Document) -> String {
        let mut out = String::new();
        self.dump_node(document.root_element(), 0, &mut out);
        out
    }

    fn dump_node(&self, node: Node, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        if node.is_element() {
            let style = self.get(node);
            let class: String = node
                .attribute("class")
                .into_iter()
                .flat_map(str::split_whitespace)
                .map(|c| format!(".{c}"))
                .collect();
            let _ = writeln!(out, "{indent}{}{class}{}", node.tag_name().name(), describe(style));
            if style.display != Display::None {
                for child in node.children() {
                    self.dump_node(child, depth + 1, out);
                }
            }
        } else if let Some(text) = node.text() {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !text.is_empty() {
                let short: String = text.chars().take(60).collect();
                let more = if short.len() < text.len() { "…" } else { "" };
                let _ = writeln!(out, "{indent}\"{short}{more}\"");
            }
        }
    }
}

/// ` {display: block; ...}` for the values that differ from the initial ones.
fn describe(style: &Style) -> String {
    let initial = Style::default();
    let mut parts = Vec::new();
    if style.display != initial.display {
        parts.push(format!("display: {:?}", style.display).to_lowercase());
    }
    for (name, value) in [
        ("margin-top", style.margin_top),
        ("margin-bottom", style.margin_bottom),
        ("margin-left", style.margin_left),
        ("margin-right", style.margin_right),
    ] {
        if value != 0 {
            parts.push(format!("{name}: {value}"));
        }
    }
    if style.text_indent != 0 {
        parts.push(format!("text-indent: {}", style.text_indent));
    }
    if style.text_align != initial.text_align {
        parts.push(format!("text-align: {:?}", style.text_align).to_lowercase());
    }
    if style.page_break_before {
        parts.push("page-break-before: always".into());
    }
    if style.page_break_after {
        parts.push("page-break-after: always".into());
    }
    if !style.text_transform.is_empty() {
        parts.push(format!("text-transform: {}", style.text_transform.join(" ")));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" {{{}}}", parts.join("; "))
    }
}

/// A roxmltree element as simplecss matches it.
struct XmlElement<'a, 'input>(Node<'a, 'input>);

impl Element for XmlElement<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(XmlElement)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(XmlElement)
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.0.tag_name().name() == name
    }

    fn attribute_matches(&self, local_name: &str, operator: AttributeOperator<'_>) -> bool {
        self.0.attribute(local_name).is_some_and(|v| operator.matches(v))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        match class {
            PseudoClass::FirstChild => self.0.prev_sibling_element().is_none(),
            PseudoClass::Lang(lang) => self
                .0
                .ancestors()
                .find_map(|n| n.attribute((roxmltree::NS_XML_URI, "lang")))
                .is_some_and(|v| AttributeOperator::StartsWith(lang).matches(v)),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each directory under `tests/style` holds `input.xml`, `style.css` and
    /// `expected.txt`: the warnings, each prefixed `warning: `, then the dump.
    #[test]
    fn fixtures() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/style");
        let mut dirs: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        dirs.sort();
        assert!(!dirs.is_empty());
        for dir in dirs {
            let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
            let (xml, css, expected) = (read("input.xml"), read("style.css"), read("expected.txt"));
            let document = Document::parse(&xml).unwrap();
            let (stylesheet, warnings) = Stylesheet::parse(&css);
            let mut actual: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
            actual += &Styles::compute(&document, &stylesheet).dump(&document);
            assert_eq!(actual, expected, "fixture {}", dir.display());
        }
    }
}
