//! CSS syntax: the stylesheet into style rules and `@page` and `@volume` rules, with
//! `cssparser`, the rules of sheets it `@import`s first;
//! selectors parsed and matched against the document's elements, with `selectors`.
//!
//! Declarations are kept as their name and the text of their value, which `style` and
//! `page` read: braille CSS values are not those of print CSS.
//!
//! Selectors are those of Selectors Level 4 that need no document state: types,
//! classes, ids, attributes, combinators, `:first-child`, `:last-child`,
//! `:nth-child()`, `:not()`, `:root`, `:empty`, and `:lang()` from `xml:lang`; and
//! the pseudo-elements `::marker`, `::before` and `::after`.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::ptr::NonNull;

use xmloxide::{Document, NodeId};

use crate::dom;
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, SourceLocation, StyleSheetParser,
    ToCss, Token,
};
use precomputed_hash::PrecomputedHash;
use selectors::attr::{AttrSelectorOperation, CaseSensitivity, NamespaceConstraint};
use selectors::bloom::BloomFilter;
use selectors::context::{
    MatchingContext, MatchingForInvalidation, MatchingMode, NeedsSelectorFlags, QuirksMode,
    SelectorCaches,
};
use selectors::matching::{ElementSelectorFlags, matches_selector};
use selectors::parser::{ParseRelative, Selector, SelectorParseErrorKind};
use selectors::{OpaqueElement, SelectorImpl, SelectorList};

/// A declaration as written: `name: value`, possibly `!important`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    name: String,
    value: String,
    important: bool,
}

impl Declaration {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn important(&self) -> bool {
        self.important
    }
}

/// A style rule: its selectors, as written and parsed, and its declarations.
pub struct StyleRule {
    source: String,
    /// What the warnings of its stylesheet start with: empty for the stylesheet given,
    /// the path and `: ` for one it imports.
    sheet: String,
    selectors: Vec<Selector<Impl>>,
    declarations: Vec<Declaration>,
}

impl StyleRule {
    /// The selectors as written.
    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn sheet(&self) -> &str {
        &self.sheet
    }

    pub fn selectors(&self) -> &[Selector<Impl>] {
        &self.selectors
    }

    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }
}

/// An `@page`, `@volume` or `@-louis-contents` rule: its name, its prelude as written
/// (empty for none), its declarations and the at-rules in it, such as margin boxes,
/// each by name.
pub struct PageRule {
    name: String,
    prelude: String,
    /// Those of the sheet the rule is in, for selectors in its declarations.
    namespaces: Namespaces,
    declarations: Vec<Declaration>,
    at_rules: Vec<(String, Vec<Declaration>)>,
}

impl PageRule {
    /// `page`, `volume` or `-louis-contents`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The prelude as written, empty for none: the page or volume selector, or the
    /// contents list's id.
    pub fn prelude(&self) -> &str {
        &self.prelude
    }

    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    pub fn namespaces(&self) -> &Namespaces {
        &self.namespaces
    }

    /// The at-rules in the rule, each by name.
    pub fn at_rules(&self) -> &[(String, Vec<Declaration>)] {
        &self.at_rules
    }
}

/// The namespaces a stylesheet's `@namespace` rules declare, for its own selectors
/// only, as CSS scopes them: not for the sheets it imports.
#[derive(Debug, Clone, Default)]
pub struct Namespaces {
    default: Option<String>,
    prefixes: BTreeMap<String, String>,
}

/// Reads a stylesheet that `@import` names, by its path.
pub type Load<'a> = dyn FnMut(&Path) -> Result<String, String> + 'a;

/// How the braille is laid out, which media queries ask about: always a grid of cells
/// that does not change once laid out. The command line's `--layout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
#[cfg_attr(test, derive(serde::Deserialize), serde(rename_all = "lowercase"))]
pub enum Layout {
    /// On pages, as `@page` says
    #[default]
    Paged,
    /// One continuous stream of lines, without pages or volumes, for a braille display
    /// or notetaker
    Continuous,
}

impl Layout {
    /// Whether the layout has the media feature `name`, with `value` if given; `None`
    /// for a feature or value it does not know. Without a value a feature holds unless
    /// its value is `0` or `none`.
    fn has(self, name: &str, value: Option<&str>) -> Option<bool> {
        let overflow = match self {
            Layout::Paged => "paged",
            Layout::Continuous => "scroll",
        };
        let (actual, values): (&str, &[&str]) = match name {
            "grid" => ("1", &["0", "1"]),
            "overflow-block" => (overflow, &["none", "scroll", "paged"]),
            "update" => ("none", &["none", "slow", "fast"]),
            _ => return None,
        };
        match value {
            None => Some(!["0", "none"].contains(&actual)),
            Some(value) if values.contains(&value) => Some(value == actual),
            Some(_) => None,
        }
    }
}

/// The rules of `css` for `layout`, read from `path`, in source order, each `@import`
/// replaced by the rules of the sheet it names, which `load` reads; with a warning for
/// each part that cannot be parsed and is dropped.
pub fn parse(
    css: &str,
    path: &Path,
    layout: Layout,
    load: &mut Load,
) -> (Vec<StyleRule>, Vec<PageRule>, Vec<String>) {
    let mut sheet = (Vec::new(), Vec::new(), Vec::new());
    let source = Source {
        path: &normalize(path),
        prefix: "",
        layout,
    };
    parse_sheet(css, &source, load, &mut vec![], &mut sheet);
    sheet
}

/// Where a sheet being parsed comes from: its path, the prefix of its warnings, and the
/// layout its media queries are evaluated for.
struct Source<'a> {
    path: &'a Path,
    prefix: &'a str,
    layout: Layout,
}

/// Parse `css`, from `source`, into `sheet`; `importing` are the sheets that import
/// it, to stop at cycles.
fn parse_sheet(
    css: &str,
    source: &Source,
    load: &mut Load,
    importing: &mut Vec<PathBuf>,
    sheet: &mut (Vec<StyleRule>, Vec<PageRule>, Vec<String>),
) {
    let mut input = Parser::new(css);
    let mut top = TopLevel {
        layout: source.layout,
        ..TopLevel::default()
    };
    let rules: Vec<_> = StyleSheetParser::new(&mut input, &mut top)
        .map(|rule| rule.map_err(cannot_parse))
        .collect();
    take_rules(rules, source, load, importing, sheet);
}

/// The warning for a rule that cannot be parsed, from its source and location.
fn cannot_parse((_, source, location): (Error, &str, SourceLocation)) -> String {
    format!("line {}: cannot parse {}", location.line + 1, source.trim())
}

/// Take `rules` of the sheet at `path` into `sheet`, as [`parse_sheet`] says.
fn take_rules(
    rules: Vec<Result<Rule, String>>,
    source: &Source,
    load: &mut Load,
    importing: &mut Vec<PathBuf>,
    sheet: &mut (Vec<StyleRule>, Vec<PageRule>, Vec<String>),
) {
    let (path, prefix) = (source.path, source.prefix);
    for rule in rules {
        let warnings = &mut sheet.2;
        match rule {
            Ok(Rule::Namespace | Rule::Skipped) => {}
            Ok(Rule::Unsupported(warning)) => warnings.push(format!("{prefix}{warning}")),
            Ok(Rule::Media(rules)) => take_rules(rules, source, load, importing, sheet),
            Ok(Rule::Import(url)) => {
                let target = normalize(&path.parent().unwrap_or(Path::new("")).join(&url));
                if target == path || importing.contains(&target) {
                    warnings.push(format!("{prefix}@import {url} imports itself"));
                    continue;
                }
                match load(&target) {
                    Ok(text) => {
                        importing.push(path.to_path_buf());
                        let prefix = format!("{}: ", target.display());
                        let imported = Source {
                            path: &target,
                            prefix: &prefix,
                            layout: source.layout,
                        };
                        parse_sheet(&text, &imported, load, importing, sheet);
                        importing.pop();
                    }
                    Err(e) => warnings.push(format!("{prefix}@import {url}: {e}")),
                }
            }
            Ok(Rule::Style(mut rule, nested)) => {
                rule.sheet = prefix.to_string();
                for name in nested {
                    warnings.push(format!(
                        "{prefix}{}: nested @{name} is not supported",
                        rule.source
                    ));
                }
                sheet.0.push(rule);
            }
            Ok(Rule::Page(rule)) => {
                sheet.1.push(rule);
            }
            Err(warning) => warnings.push(format!("{prefix}{warning}")),
        }
    }
}

/// `path` with `.` dropped and `..` taken back where it can be.
fn normalize(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(normal.components().next_back(), Some(Component::Normal(_))) =>
            {
                normal.pop();
            }
            component => normal.push(component),
        }
    }
    normal
}

enum Rule {
    /// With the names of the at-rules nested in it, which are dropped.
    Style(StyleRule, Vec<String>),
    Page(PageRule),
    /// The URL of an `@import`.
    Import(String),
    /// An `@namespace`, already taken into the sheet's namespaces.
    Namespace,
    /// The rules of an `@media` that applies, or a warning for each that cannot be
    /// parsed or names a deprecated media type.
    Media(Vec<Result<Rule, String>>),
    /// An `@media` or `@import` for other media, which a braille renderer leaves out.
    Skipped,
    /// An `@media` or `@import` with a media query that is not supported, with a
    /// warning.
    Unsupported(String),
}

/// Whether the media query list `media` holds for `layout`, as Media Queries 4
/// evaluates it: of the media types only `all` matches, and of the media features
/// those [`Layout::has`] knows. `Err` names what is not supported.
fn for_layout(media: &str, layout: Layout) -> Result<bool, String> {
    if media.trim().is_empty() {
        return Ok(true);
    }
    let mut taken = false;
    for query in media.split(',') {
        let spaced = query
            .to_ascii_lowercase()
            .replace('(', " ( ")
            .replace(')', " ) ")
            .replace(':', " : ");
        let tokens: Vec<&str> = spaced.split_whitespace().collect();
        let mut query = Query {
            tokens: &tokens,
            next: 0,
            layout,
        };
        let holds = query.query()?;
        if query.next < tokens.len() {
            return Err(format!("cannot parse {}", tokens.join(" ")));
        }
        taken |= holds;
    }
    Ok(taken)
}

/// A media query being read, token by token.
struct Query<'t> {
    tokens: &'t [&'t str],
    next: usize,
    layout: Layout,
}

impl<'t> Query<'t> {
    fn peek(&self) -> Option<&'t str> {
        self.tokens.get(self.next).copied()
    }

    fn take(&mut self, token: &str) -> bool {
        let found = self.peek() == Some(token);
        self.next += usize::from(found);
        found
    }

    fn word(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(word) if !["(", ")", ":"].contains(&word) => {
                self.next += 1;
                Ok(word.to_string())
            }
            _ => Err(format!("cannot parse {}", self.tokens.join(" "))),
        }
    }

    /// A whole query: a media type with its conditions, or conditions alone.
    fn query(&mut self) -> Result<bool, String> {
        let starts_condition = self.peek() == Some("(")
            || self.peek() == Some("not") && self.tokens.get(self.next + 1) == Some(&"(");
        if starts_condition {
            return self.condition(true);
        }
        let negated = self.take("not");
        if !negated {
            self.take("only");
        }
        let media_type = self.word()?;
        let mut holds = media_type == "all";
        if self.take("and") {
            holds &= self.condition(false)?;
        }
        Ok(holds != negated)
    }

    /// Conditions joined by `and`, or by `or` if `or` is allowed, but not both.
    fn condition(&mut self, or: bool) -> Result<bool, String> {
        if self.take("not") {
            return Ok(!self.in_parens()?);
        }
        let mut holds = self.in_parens()?;
        let joiner = match self.peek() {
            Some("or") if or => "or",
            _ => "and",
        };
        while self.take(joiner) {
            let next = self.in_parens()?;
            holds = if joiner == "and" {
                holds && next
            } else {
                holds || next
            };
        }
        Ok(holds)
    }

    /// A condition or a media feature in parentheses.
    fn in_parens(&mut self) -> Result<bool, String> {
        if !self.take("(") {
            return Err(format!("cannot parse {}", self.tokens.join(" ")));
        }
        let holds = match self.peek() {
            Some("(") | Some("not") => self.condition(true)?,
            _ => {
                let name = self.word()?;
                let value = match self.take(":") {
                    true => Some(self.word()?),
                    false => None,
                };
                let has = self.layout.has(&name, value.as_deref());
                has.ok_or_else(|| match &value {
                    Some(value) => format!("media feature ({name}: {value}) is not supported"),
                    None => format!("media feature ({name}) is not supported"),
                })?
            }
        };
        match self.take(")") {
            true => Ok(holds),
            false => Err(format!("cannot parse {}", self.tokens.join(" "))),
        }
    }
}

/// A warning for each deprecated braille media type `media` names, with the media
/// features to use instead.
fn deprecated(rule: &str, media: &str) -> Vec<String> {
    let names: Vec<String> = media
        .split(|c: char| c == ',' || c == '(' || c == ')' || c.is_whitespace())
        .map(str::to_ascii_lowercase)
        .collect();
    [
        ("embossed", "(grid) and (overflow-block: paged)"),
        ("braille", "(grid) and (overflow-block: scroll)"),
    ]
    .into_iter()
    .filter(|(media_type, _)| names.iter().any(|name| name == media_type))
    .map(|(media_type, instead)| {
        format!(
            "@{rule} {media}: the media type {media_type} is deprecated and matches \
             nothing; use {instead}"
        )
    })
    .collect()
}

/// The rule an `@media` or `@import` with `media` becomes for `layout`: `rule` if it
/// applies, with a warning for each deprecated media type it names.
fn for_media(name: &str, media: &str, layout: Layout, rule: Rule) -> Rule {
    let applied = match for_layout(media, layout) {
        Ok(true) => rule,
        Ok(false) => Rule::Skipped,
        Err(reason) => Rule::Unsupported(format!("@{name} {media}: {reason}")),
    };
    let warnings = deprecated(name, media);
    if warnings.is_empty() {
        return applied;
    }
    Rule::Media(warnings.into_iter().map(Err).chain([Ok(applied)]).collect())
}

type Error = ParseError<SelectorParseErrorKind>;

/// Parses a sheet's top-level rules, keeping the namespaces it declares. `@import`
/// must come before all other rules and `@namespace` before all but `@import`; one
/// that comes later is invalid, and reported as a rule that cannot be parsed.
#[derive(Default)]
struct TopLevel {
    /// The layout media queries are evaluated for.
    layout: Layout,
    namespaces: Namespaces,
    /// Whether an `@namespace` has come.
    namespace_rules: bool,
    /// Whether a rule other than `@import` and `@namespace` has come.
    other_rules: bool,
}

impl<'i> QualifiedRuleParser<'i> for TopLevel {
    type Prelude = (String, SelectorList<Impl>);
    type QualifiedRule = Rule;
    type Error = SelectorParseErrorKind;

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<Self::Prelude, Error> {
        let start = input.position();
        self.other_rules = true;
        let parser = SelectorParser {
            namespaces: &self.namespaces,
        };
        let selectors = SelectorList::parse(&parser, input, ParseRelative::No)?;
        Ok((input.slice_from(start).trim().to_string(), selectors))
    }

    fn parse_block(
        &mut self,
        (source, selectors): Self::Prelude,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<Rule, Error> {
        let (declarations, nested) = body(input);
        let rule = StyleRule {
            source,
            sheet: String::new(),
            selectors: selectors.slice().to_vec(),
            declarations,
        };
        Ok(Rule::Style(
            rule,
            nested.into_iter().map(|(name, _)| name).collect(),
        ))
    }
}

impl<'i> AtRuleParser<'i> for TopLevel {
    /// The rule's name and its prelude: the selector, the URL of an `@import`, or an
    /// `@namespace`'s prefix (empty for the default) and URL, a space between.
    type Prelude = (String, String);
    type AtRule = Rule;
    type Error = SelectorParseErrorKind;

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<(String, String), Error> {
        let name = name.to_ascii_lowercase();
        if name == "import" {
            let url = input.expect_url_or_string()?.to_string();
            let start = input.position();
            while input.next().is_ok() {}
            let media = input.slice_from(start).trim();
            return Ok((name, format!("{url}\n{media}")));
        }
        if name == "namespace" {
            let prefix = input
                .try_parse(|input| input.expect_ident_cloned())
                .map_or(String::new(), |prefix| prefix.to_string());
            let url = input.expect_url_or_string()?.to_string();
            input.expect_exhausted()?;
            return Ok((name, format!("{prefix} {url}")));
        }
        if !["media", "page", "volume", "-louis-contents"].contains(&name.as_str()) {
            return Err(input.new_error_for_next_token());
        }
        self.other_rules = true;
        let start = input.position();
        while input.next().is_ok() {}
        Ok((name, input.slice_from(start).trim().to_string()))
    }

    fn parse_block(
        &mut self,
        (name, prelude): (String, String),
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<Rule, Error> {
        if name == "import" || name == "namespace" {
            return Err(input.new_error_for_next_token());
        }
        if name == "media" {
            let rules: Vec<_> = StyleSheetParser::new(input, self)
                .map(|rule| rule.map_err(cannot_parse))
                .collect();
            return Ok(for_media(&name, &prelude, self.layout, Rule::Media(rules)));
        }
        let (declarations, at_rules) = body(input);
        Ok(Rule::Page(PageRule {
            name,
            prelude,
            namespaces: self.namespaces.clone(),
            declarations,
            at_rules,
        }))
    }

    fn rule_without_block(
        &mut self,
        (name, prelude): (String, String),
        _: &ParserState,
    ) -> Result<Rule, ()> {
        match name.as_str() {
            "import" if self.other_rules || self.namespace_rules => Err(()),
            "import" => {
                let (url, media) = prelude.split_once('\n').ok_or(())?;
                let import = Rule::Import(url.to_string());
                Ok(for_media("import", media, self.layout, import))
            }
            "namespace" if self.other_rules => Err(()),
            "namespace" => {
                self.namespace_rules = true;
                let (prefix, url) = prelude.split_once(' ').ok_or(())?;
                match prefix {
                    "" => self.namespaces.default = Some(url.to_string()),
                    _ => {
                        let prefixes = &mut self.namespaces.prefixes;
                        prefixes.insert(prefix.to_string(), url.to_string());
                    }
                }
                Ok(Rule::Namespace)
            }
            _ => Err(()),
        }
    }
}

/// The declarations of a block, and the at-rules nested in it with their declarations.
/// Declarations that cannot be parsed are dropped.
fn body(input: &mut Parser) -> (Vec<Declaration>, Vec<(String, Vec<Declaration>)>) {
    let mut declarations = Vec::new();
    let mut nested = Vec::new();
    for item in RuleBodyParser::new(input, &mut Body).flatten() {
        match item {
            Item::Declaration(declaration) => declarations.push(declaration),
            Item::AtRule(name, inner) => nested.push((name, inner)),
        }
    }
    (declarations, nested)
}

enum Item {
    Declaration(Declaration),
    AtRule(String, Vec<Declaration>),
}

struct Body;

impl<'i> DeclarationParser<'i> for Body {
    type Declaration = Item;
    type Error = SelectorParseErrorKind;

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        _: &ParserState,
    ) -> Result<Item, Error> {
        // The value runs up to `!important` or the end.
        let start = input.position();
        loop {
            let state = input.state();
            match input.next() {
                Ok(Token::Delim('!')) => {
                    input.reset(&state);
                    break;
                }
                Ok(_) => continue,
                Err(_) => break,
            }
        }
        let value = input.slice_from(start).trim().to_string();
        let important = input.try_parse(cssparser::parse_important).is_ok();
        input.expect_exhausted()?;
        Ok(Item::Declaration(Declaration {
            name: name.to_string(),
            value,
            important,
        }))
    }
}

impl<'i> AtRuleParser<'i> for Body {
    type Prelude = String;
    type AtRule = Item;
    type Error = SelectorParseErrorKind;

    fn parse_prelude(&mut self, name: CowRcStr<'i>, _: &mut Parser<'i>) -> Result<String, Error> {
        Ok(name.to_string())
    }

    fn parse_block(
        &mut self,
        name: String,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<Item, Error> {
        Ok(Item::AtRule(name, body(input).0))
    }
}

impl<'i> QualifiedRuleParser<'i> for Body {
    type Prelude = ();
    type QualifiedRule = Item;
    type Error = SelectorParseErrorKind;
}

impl<'i> RuleBodyItemParser<'i, Item, SelectorParseErrorKind> for Body {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        false
    }
}

/// The selectors of the list `text`, as in a style rule's prelude, with the prefixes
/// of `namespaces`.
pub fn parse_selectors(text: &str, namespaces: &Namespaces) -> Option<Vec<Selector<Impl>>> {
    let mut input = Parser::new(text);
    let parser = SelectorParser { namespaces };
    let list = SelectorList::parse(&parser, &mut input, ParseRelative::No).ok()?;
    Some(list.slice().to_vec())
}

/// Whether `selector` matches `element`; for a selector of a pseudo-element, whether
/// it matches the element the pseudo-element belongs to.
pub fn matches(selector: &Selector<Impl>, document: &Document, element: NodeId) -> bool {
    let mode = match selector.pseudo_element() {
        Some(_) => MatchingMode::ForStatelessPseudoElement,
        None => MatchingMode::Normal,
    };
    let mut caches = SelectorCaches::default();
    let mut context = MatchingContext::new(
        mode,
        None,
        &mut caches,
        QuirksMode::NoQuirks,
        NeedsSelectorFlags::No,
        MatchingForInvalidation::No,
    );
    let element = XmlElement {
        document,
        node: element,
    };
    matches_selector(selector, 0, None, element, &mut context)
}

/// The selector types of this crate: strings for names and values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Impl;

impl SelectorImpl for Impl {
    type ExtraMatchingData<'a> = ();
    type AttrValue = CssString;
    type Identifier = CssString;
    type LocalName = CssString;
    type NamespaceUrl = CssString;
    type NamespacePrefix = CssString;
    type BorrowedNamespaceUrl = str;
    type BorrowedLocalName = str;
    type NonTSPseudoClass = PseudoClass;
    type PseudoElement = PseudoElement;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CssString(String);

impl From<&str> for CssString {
    fn from(s: &str) -> Self {
        CssString(s.to_string())
    }
}

impl Borrow<str> for CssString {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for CssString {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl ToCss for CssString {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        cssparser::serialize_identifier(&self.0, dest)
    }
}

impl PrecomputedHash for CssString {
    // Only for selectors' Bloom filters, which this crate does not use.
    fn precomputed_hash(&self) -> u32 {
        self.0
            .bytes()
            .fold(0u32, |hash, b| hash.wrapping_mul(31).wrapping_add(b as u32))
    }
}

/// The pseudo-classes selectors leaves to the implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PseudoClass {
    Lang(String),
}

impl selectors::parser::NonTSPseudoClass for PseudoClass {
    fn is_active_or_hover(&self) -> bool {
        false
    }

    fn is_user_action_state(&self) -> bool {
        false
    }
}

impl ToCss for PseudoClass {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        match self {
            PseudoClass::Lang(lang) => write!(dest, ":lang({lang})"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PseudoElement {
    Marker,
    Before,
    After,
}

impl selectors::parser::PseudoElement for PseudoElement {}

impl ToCss for PseudoElement {
    fn to_css<W: fmt::Write>(&self, dest: &mut W) -> fmt::Result {
        dest.write_str(match self {
            PseudoElement::Marker => "::marker",
            PseudoElement::Before => "::before",
            PseudoElement::After => "::after",
        })
    }
}

struct SelectorParser<'n> {
    namespaces: &'n Namespaces,
}

impl<'i> selectors::Parser<'i> for SelectorParser<'_> {
    type Impl = Impl;
    type Error = SelectorParseErrorKind;

    fn default_namespace(&self) -> Option<CssString> {
        self.namespaces.default.as_deref().map(CssString::from)
    }

    fn namespace_for_prefix(&self, prefix: &CssString) -> Option<CssString> {
        let url = self.namespaces.prefixes.get(&prefix.0)?;
        Some(CssString::from(url.as_str()))
    }

    fn parse_pseudo_element(&self, name: &str) -> Result<PseudoElement, Error> {
        match name.to_ascii_lowercase().as_str() {
            "marker" => Ok(PseudoElement::Marker),
            "before" => Ok(PseudoElement::Before),
            "after" => Ok(PseudoElement::After),
            _ => Err(ParseError::custom(
                SelectorParseErrorKind::UnsupportedPseudoClassOrElement,
            )),
        }
    }

    fn parse_non_ts_functional_pseudo_class(
        &self,
        name: &str,
        parser: &mut Parser<'i>,
        _after_part: bool,
    ) -> Result<PseudoClass, Error> {
        if name.eq_ignore_ascii_case("lang") {
            Ok(PseudoClass::Lang(
                parser.expect_ident_or_string()?.to_string(),
            ))
        } else {
            Err(ParseError::custom(
                SelectorParseErrorKind::UnsupportedPseudoClassOrElement,
            ))
        }
    }
}

/// An element as selectors matches it.
#[derive(Debug, Clone, Copy)]
struct XmlElement<'a> {
    document: &'a Document,
    node: NodeId,
}

impl XmlElement<'_> {
    fn at(&self, node: NodeId) -> Self {
        XmlElement { node, ..*self }
    }

    /// The first element among `node` and the nodes `step` goes on to from it.
    fn element_from(
        &self,
        mut node: Option<NodeId>,
        step: fn(&Document, NodeId) -> Option<NodeId>,
    ) -> Option<Self> {
        while let Some(id) = node {
            if self.document.is_element(id) {
                return Some(self.at(id));
            }
            node = step(self.document, id);
        }
        None
    }

    fn name(&self) -> (Option<&str>, Option<&str>) {
        (
            self.document.node_name(self.node),
            self.document.node_namespace(self.node),
        )
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        dom::attribute(self.document, self.node, None, name)
    }
}

impl selectors::Element for XmlElement<'_> {
    type Impl = Impl;

    fn opaque(&self) -> OpaqueElement {
        // A token for the node, unique within its document, never dereferenced.
        let token = std::ptr::without_provenance_mut::<()>(self.node.into_raw() as usize);
        OpaqueElement::from_ptr(NonNull::new(token).unwrap())
    }

    fn parent_element(&self) -> Option<Self> {
        let parent = self.document.parent(self.node)?;
        self.document.is_element(parent).then(|| self.at(parent))
    }

    fn parent_node_is_shadow_root(&self) -> bool {
        false
    }

    fn containing_shadow_host(&self) -> Option<Self> {
        None
    }

    fn is_pseudo_element(&self) -> bool {
        false
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        let previous = self.document.prev_sibling(self.node);
        self.element_from(previous, Document::prev_sibling)
    }

    fn next_sibling_element(&self) -> Option<Self> {
        let next = self.document.next_sibling(self.node);
        self.element_from(next, Document::next_sibling)
    }

    fn first_element_child(&self) -> Option<Self> {
        let first = self.document.first_child(self.node);
        self.element_from(first, Document::next_sibling)
    }

    fn is_html_element_in_html_document(&self) -> bool {
        false
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.name().0 == Some(name)
    }

    fn has_namespace(&self, ns: &str) -> bool {
        self.name().1.unwrap_or("") == ns
    }

    fn is_same_type(&self, other: &Self) -> bool {
        self.name() == other.name()
    }

    fn attr_matches(
        &self,
        ns: &NamespaceConstraint<&CssString>,
        local_name: &CssString,
        operation: &AttrSelectorOperation<&CssString>,
    ) -> bool {
        let attributes = self.document.attributes(self.node);
        attributes.iter().any(|attribute| {
            let in_namespace = match ns {
                NamespaceConstraint::Any => true,
                NamespaceConstraint::Specific(ns) => {
                    attribute.namespace.as_deref().unwrap_or("") == ns.0
                }
            };
            in_namespace && attribute.name == local_name.0 && operation.eval_str(&attribute.value)
        })
    }

    fn match_non_ts_pseudo_class(&self, pc: &PseudoClass, _: &mut MatchingContext<Impl>) -> bool {
        match pc {
            PseudoClass::Lang(lang) => self
                .document
                .ancestors(self.node)
                .find_map(|n| dom::lang(self.document, n))
                .is_some_and(|value| {
                    value.eq_ignore_ascii_case(lang)
                        || value.len() > lang.len()
                            && value[..lang.len()].eq_ignore_ascii_case(lang)
                            && value.as_bytes()[lang.len()] == b'-'
                }),
        }
    }

    // Callers pick the rules of the pseudo-element they compute.
    fn match_pseudo_element(&self, _: &PseudoElement, _: &mut MatchingContext<Impl>) -> bool {
        true
    }

    fn apply_selector_flags(&self, _: ElementSelectorFlags) {}

    fn is_link(&self) -> bool {
        false
    }

    fn is_html_slot_element(&self) -> bool {
        false
    }

    fn has_id(&self, id: &CssString, case_sensitivity: CaseSensitivity) -> bool {
        self.attribute("id")
            .is_some_and(|value| case_sensitivity.eq(value.as_bytes(), id.0.as_bytes()))
    }

    fn has_class(&self, name: &CssString, case_sensitivity: CaseSensitivity) -> bool {
        self.attribute("class").is_some_and(|classes| {
            classes
                .split_whitespace()
                .any(|class| case_sensitivity.eq(class.as_bytes(), name.0.as_bytes()))
        })
    }

    fn has_custom_state(&self, _: &CssString) -> bool {
        false
    }

    fn imported_part(&self, _: &CssString) -> Option<CssString> {
        None
    }

    fn is_part(&self, _: &CssString) -> bool {
        false
    }

    fn is_empty(&self) -> bool {
        !self.document.children(self.node).any(|child| {
            self.document.is_element(child)
                || dom::text(self.document, child).is_some_and(|t| !t.is_empty())
        })
    }

    fn is_root(&self) -> bool {
        self.document.parent(self.node) == Some(self.document.root())
    }

    fn add_element_unique_hashes(&self, _: &mut BloomFilter) -> bool {
        false
    }
}
