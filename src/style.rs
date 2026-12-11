//! The cascade: a computed style for every element of a document.
//!
//! The stylesheet is parsed once into typed declarations; a declaration with an unknown
//! property or a value out of the supported subset gives a warning and is dropped, as
//! CSS drops invalid declarations. A rule with several selectors counts once per
//! selector. Rules apply by specificity and then source order, normal declarations
//! before `!important` ones, so the last one applied wins.
//!
//! `::before` and `::after` have a style of their own when their rules give them
//! `content`. It inherits from the element's style. Their text is the content's
//! strings, `attr()` values and `counter()` values, joined.
//!
//! Counters follow CSS: `counter-reset` starts one on an element, in scope for the
//! element, its descendants and its following siblings; `counter-increment` adds to
//! the one in scope, or starts one at 0 there. Elements are counted in document
//! order, the element first, then its `::before`, its children and its `::after`;
//! elements with `display: none` and their descendants are not counted.

use std::collections::HashMap;

use roxmltree::{Document, Node, NodeId};
use selectors::parser::Selector;

use crate::css::{self, Impl, PseudoElement};
use crate::page::Page;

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
    display: Display,
    margin_top: u32,
    margin_bottom: u32,
    margin_left: u32,
    margin_right: u32,
    /// Inherited.
    text_indent: i32,
    /// Inherited.
    text_align: TextAlign,
    page_break_before: bool,
    page_break_after: bool,
    /// Emphasis classes of the table, such as `italic`, as written in the stylesheet;
    /// empty for `auto`. Inherited cumulatively, as braille CSS specifies: an element's
    /// own keywords, then its parent's, without duplicates.
    text_transform: Vec<String>,
    /// What a `::before` or `::after` holds; `None` for `none` and `normal`.
    content: Option<Vec<Item>>,
    counter_reset: Vec<(String, i32)>,
    counter_increment: Vec<(String, i32)>,
}

/// A part of `content`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    String(String),
    Attr(String),
    Counter(String),
}

impl Style {
    pub fn display(&self) -> Display {
        self.display
    }

    pub fn margin_top(&self) -> u32 {
        self.margin_top
    }

    pub fn margin_bottom(&self) -> u32 {
        self.margin_bottom
    }

    pub fn margin_left(&self) -> u32 {
        self.margin_left
    }

    pub fn margin_right(&self) -> u32 {
        self.margin_right
    }

    pub fn text_indent(&self) -> i32 {
        self.text_indent
    }

    pub fn text_align(&self) -> TextAlign {
        self.text_align
    }

    pub fn page_break_before(&self) -> bool {
        self.page_break_before
    }

    pub fn page_break_after(&self) -> bool {
        self.page_break_after
    }

    pub fn text_transform(&self) -> &[String] {
        &self.text_transform
    }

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
    Content(Option<Vec<Item>>),
    CounterReset(Vec<(String, i32)>),
    CounterIncrement(Vec<(String, i32)>),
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
            "content" => Declaration::Content(match value {
                "none" | "normal" => None,
                _ => Some(content(value)?),
            }),
            "counter-reset" => Declaration::CounterReset(counters(value, 0)?),
            "counter-increment" => Declaration::CounterIncrement(counters(value, 1)?),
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
            Declaration::Content(v) => style.content = v,
            Declaration::CounterReset(v) => style.counter_reset = v,
            Declaration::CounterIncrement(v) => style.counter_increment = v,
        }
    }
}

/// The parts of a `content` value: strings, `attr(name)` and `counter(name)` with
/// the decimal style; `None` if it has anything else.
fn content(value: &str) -> Option<Vec<Item>> {
    use cssparser::{ParseError, Token};
    let mut input = cssparser::Parser::new(value);
    let mut items = Vec::new();
    while let Ok(token) = input.next() {
        let function = match token {
            Token::QuotedString(s) => {
                items.push(Item::String(s.to_string()));
                continue;
            }
            Token::Function(name) => name.to_ascii_lowercase(),
            _ => return None,
        };
        let item = input.parse_nested_block(|input| -> Result<Item, ParseError<()>> {
            let name = input.expect_ident()?.to_string();
            let item = match function.as_str() {
                "attr" => Item::Attr(name),
                "counter" => {
                    if !input.is_exhausted() {
                        input.expect_comma()?;
                        let style = input.expect_ident()?;
                        if !style.eq_ignore_ascii_case("decimal") {
                            return Err(ParseError::custom(()));
                        }
                    }
                    Item::Counter(name)
                }
                _ => return Err(ParseError::custom(())),
            };
            input.expect_exhausted()?;
            Ok(item)
        });
        items.push(item.ok()?);
    }
    Some(items)
}

/// The counters of a `counter-reset` or `counter-increment` value: names, each with
/// an optional integer, `default` without; none for `none`.
fn counters(value: &str, default: i32) -> Option<Vec<(String, i32)>> {
    if value == "none" {
        return Some(Vec::new());
    }
    let mut counters: Vec<(String, i32)> = Vec::new();
    for word in value.split_whitespace() {
        match (word.parse::<i32>(), counters.last_mut()) {
            (Ok(n), Some(last)) if last.1 == default => last.1 = n,
            (Ok(_), _) => return None,
            (Err(_), _) => counters.push((word.to_string(), default)),
        }
    }
    Some(counters)
}

/// The counters in scope during the walk: name, value, and the depth of the element
/// that started it, so they can be dropped when its parent ends.
#[derive(Clone, Default)]
struct Counters(Vec<(String, i32, usize)>);

impl Counters {
    fn apply(&mut self, style: &Style, depth: usize) {
        for (name, value) in &style.counter_reset {
            match self.0.iter_mut().rev().find(|c| &c.0 == name) {
                Some(counter) if counter.2 == depth => counter.1 = *value,
                _ => self.0.push((name.clone(), *value, depth)),
            }
        }
        for (name, value) in &style.counter_increment {
            match self.0.iter_mut().rev().find(|c| &c.0 == name) {
                Some(counter) => counter.1 += value,
                None => self.0.push((name.clone(), *value, depth)),
            }
        }
    }

    fn get(&self, name: &str) -> i32 {
        self.0.iter().rev().find(|c| c.0 == name).map_or(0, |c| c.1)
    }

    /// Drop the counters started below `depth`.
    fn end(&mut self, depth: usize) {
        self.0.retain(|c| c.2 <= depth);
    }
}

/// The text of `items` for a pseudo-element of `element`.
fn resolve(items: &[Item], element: Node, counters: &Counters) -> String {
    items
        .iter()
        .map(|item| match item {
            Item::String(s) => s.clone(),
            Item::Attr(name) => element
                .attribute(name.as_str())
                .unwrap_or_default()
                .to_string(),
            Item::Counter(name) => counters.get(name).to_string(),
        })
        .collect()
}

struct Rule {
    selector: Selector<Impl>,
    declarations: Vec<(Declaration, bool)>,
}

/// A parsed stylesheet: its style rules ordered by specificity and then source order,
/// and its page.
pub struct Stylesheet {
    rules: Vec<Rule>,
    page: Page,
}

impl Stylesheet {
    /// Parse `css`, with a warning for everything that is dropped.
    pub fn parse(css: &str) -> (Stylesheet, Vec<String>) {
        let (style_rules, page_rules, mut warnings) = css::parse(css);
        let mut rules = Vec::new();
        for rule in style_rules {
            let declarations: Vec<_> = rule
                .declarations
                .iter()
                .filter_map(|d| match Declaration::parse(&d.name, &d.value) {
                    Some(declaration) => Some((declaration, d.important)),
                    None => {
                        warnings.push(format!(
                            "{}: unsupported declaration {}: {}",
                            rule.source, d.name, d.value
                        ));
                        None
                    }
                })
                .collect();
            rules.extend(rule.selectors.into_iter().map(|selector| Rule {
                selector,
                declarations: declarations.clone(),
            }));
        }
        rules.sort_by_key(|rule| rule.selector.specificity());
        let (page, page_warnings) = Page::from_rules(&page_rules);
        warnings.extend(page_warnings);
        (Stylesheet { rules, page }, warnings)
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// The style of `element`, or of its pseudo-element `pseudo`, inheriting from
    /// `parent`.
    fn compute(&self, element: Node, pseudo: Option<PseudoElement>, parent: &Style) -> Style {
        let matching: Vec<_> = self
            .rules
            .iter()
            .filter(|rule| rule.selector.pseudo_element().copied() == pseudo)
            .filter(|rule| css::matches(&rule.selector, element))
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

/// The computed style of every element of a document, and of the pseudo-elements
/// that have content.
pub struct Styles {
    elements: HashMap<NodeId, Style>,
    pseudo_elements: HashMap<(NodeId, PseudoElement), (Style, String)>,
}

impl Styles {
    pub fn compute(document: &Document, stylesheet: &Stylesheet) -> Styles {
        struct Walk<'s> {
            stylesheet: &'s Stylesheet,
            styles: Styles,
            counters: Counters,
        }

        impl Walk<'_> {
            fn element(&mut self, node: Node, parent: &Style, depth: usize) {
                let style = self.stylesheet.compute(node, None, parent);
                if style.display == Display::None {
                    // not counted: count the subtree on a copy that is dropped
                    let counters = self.counters.clone();
                    self.children(node, &style, depth);
                    self.counters = counters;
                } else {
                    self.counters.apply(&style, depth);
                    self.pseudo(node, PseudoElement::Before, &style, depth);
                    self.children(node, &style, depth);
                    self.pseudo(node, PseudoElement::After, &style, depth);
                    self.counters.end(depth);
                }
                self.styles.elements.insert(node.id(), style);
            }

            fn children(&mut self, node: Node, style: &Style, depth: usize) {
                for child in node.children().filter(Node::is_element) {
                    self.element(child, style, depth + 1);
                }
            }

            fn pseudo(&mut self, node: Node, pseudo: PseudoElement, parent: &Style, depth: usize) {
                let style = self.stylesheet.compute(node, Some(pseudo), parent);
                let Some(items) = &style.content else {
                    return;
                };
                if style.display != Display::None {
                    self.counters.apply(&style, depth + 1);
                }
                let text = resolve(items, node, &self.counters);
                self.styles
                    .pseudo_elements
                    .insert((node.id(), pseudo), (style, text));
            }
        }

        let mut walk = Walk {
            stylesheet,
            styles: Styles {
                elements: HashMap::new(),
                pseudo_elements: HashMap::new(),
            },
            counters: Counters::default(),
        };
        walk.element(document.root_element(), &Style::default(), 0);
        walk.styles
    }

    pub fn get(&self, element: Node) -> &Style {
        &self.elements[&element.id()]
    }

    /// The style and text of a pseudo-element of `element`, if it has content.
    pub fn pseudo(&self, element: Node, pseudo: PseudoElement) -> Option<(&Style, &str)> {
        let (style, text) = self.pseudo_elements.get(&(element.id(), pseudo))?;
        Some((style, text))
    }

    /// The style of `element`, or of its pseudo-element `pseudo`.
    pub fn of(&self, element: Node, pseudo: Option<PseudoElement>) -> &Style {
        match pseudo {
            Some(pseudo) => &self.pseudo_elements[&(element.id(), pseudo)].0,
            None => self.get(element),
        }
    }

    #[cfg(test)]
    /// The elements with the computed values that differ from the initial ones, and
    /// text collapsed and shortened, one per line. Below `display: none` only the
    /// element itself.
    pub fn dump(&self, document: &Document) -> String {
        self.dump_node(document.root_element(), 0)
    }

    #[cfg(test)]
    fn dump_node(&self, node: Node, depth: usize) -> String {
        let indent = "  ".repeat(depth);
        if node.is_element() {
            let style = self.get(node);
            let children: String = match style.display {
                Display::None => String::new(),
                _ => node
                    .children()
                    .map(|child| self.dump_node(child, depth + 1))
                    .collect(),
            };
            let pseudo = |pseudo: PseudoElement| match self.pseudo(node, pseudo) {
                Some((style, text)) => format!(
                    "{indent}  {}{}{} {text:?}\n",
                    label(node),
                    name(pseudo),
                    describe(style)
                ),
                None => String::new(),
            };
            format!("{indent}{}{}\n", label(node), describe(style))
                + &pseudo(PseudoElement::Before)
                + &children
                + &pseudo(PseudoElement::After)
        } else if node.is_text() {
            let text = node.text().unwrap_or_default();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                return String::new();
            }
            let short: String = text.chars().take(60).collect();
            let more = if short.len() < text.len() { "…" } else { "" };
            format!("{indent}\"{short}{more}\"\n")
        } else {
            String::new()
        }
    }
}

/// `::before` or `::after`.
pub fn name(pseudo: PseudoElement) -> &'static str {
    match pseudo {
        PseudoElement::Before => "::before",
        PseudoElement::After => "::after",
    }
}

/// An element's name and classes, such as `li.a.b`.
pub fn label(node: Node) -> String {
    let classes = node
        .attribute("class")
        .into_iter()
        .flat_map(str::split_whitespace);
    classes.fold(node.tag_name().name().to_string(), |label, class| {
        label + "." + class
    })
}

#[cfg(test)]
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
        parts.push(format!(
            "text-transform: {}",
            style.text_transform.join(" ")
        ));
    }
    for (name, counters) in [
        ("counter-reset", &style.counter_reset),
        ("counter-increment", &style.counter_increment),
    ] {
        if !counters.is_empty() {
            let values: Vec<_> = counters.iter().map(|(n, v)| format!("{n} {v}")).collect();
            parts.push(format!("{name}: {}", values.join(" ")));
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" {{{}}}", parts.join("; "))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/style", |_, document, styles| styles.dump(document));
    }
}
