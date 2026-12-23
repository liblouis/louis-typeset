//! The cascade: a computed style for every element of a document.
//!
//! The stylesheet is parsed once into typed declarations; a declaration with an unknown
//! property or a value out of the supported subset gives a warning and is dropped, as
//! CSS drops invalid declarations. A rule with several selectors counts once per
//! selector. Rules apply by specificity and then source order, normal declarations
//! before `!important` ones, so the last one applied wins.
//!
//! `::before` and `::after` have a style of their own when their rules give them
//! `content`. It inherits from the element's style. Their content is the strings,
//! `attr()` values, `counter()` and `counters()` values, and `target-text()` and
//! `target-string()`, the text of the element a URL points to and the named string in
//! effect there, joined; and references
//! and leaders, which layout fills in: `target-counter(attr(href), page)` or with a
//! URL string, the number of the page the element with that id lands on, and
//! `leader("⠄")`, braille cells that fill the line. `counter(volume)` and
//! `counter(volumes)` are the number of the volume and of volumes, in a volume's front
//! matter; elsewhere they are nothing.
//!
//! `flow: <name>` takes an element out of the book into the named flow, which
//! `@volume`'s `@begin` and `@end` place at the start and end of each volume. `-louis-references: volume`
//! on an element leaves out, in each volume, its child blocks with references to no
//! page of that volume, so that a contents list lists the volume's own chapters.
//!
//! An element with `display: list-item` is a block that increments the `list-item`
//! counter, unless its `counter-increment` names that counter, and has a `::marker`,
//! inline before its `::before`. The marker's text is its `content`; by default it
//! comes from the inherited `list-style-type`: a counter style gives the `list-item`
//! counter in that style followed by `". "`, or by a space after a symbol, a string
//! gives the string, and `none` no marker. `content: none` leaves it out too.
//!
//! Counter styles are `decimal`, `lower-alpha`/`lower-latin`, `upper-alpha`/
//! `upper-latin`, `lower-roman` and `upper-roman`, and the symbols `disc`, `circle` and
//! `square`; a value out of a style's range is written in decimal.
//!
//! `string-set` gives named strings, as in CSS GCPM, for the margin boxes of the page
//! the element lands on: strings, `attr()`, counters and `content()`, the element's
//! text with white space collapsed. Unlike in GCPM, it also applies to elements with
//! `display: none`, so that print page numbers can set a string without showing.
//!
//! Counters follow CSS: `counter-reset` starts one on an element, in scope for the
//! element, its descendants and its following siblings; `counter-increment` adds to
//! the one in scope, and `counter-set` sets it, each starting one at 0 there if there
//! is none; reset first, then increment, a list item's implicit one included, then
//! set, as CSS Lists orders them. Elements are counted in document
//! order, the element first, then its `::before`, its children and its `::after`;
//! elements with `display: none` and their descendants are not counted.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use cssparser::ToCss;
use selectors::parser::Selector;
use xmloxide::{Document, NodeId};

use crate::contents::{self, Contents};
use crate::css::{self, Impl, Layout, PseudoElement};
use crate::dom;
use crate::page::Page;
use crate::volume::Volumes;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    #[default]
    Inline,
    Block,
    ListItem,
    /// A block after its siblings, wherever it is among them.
    TableFooterGroup,
    None,
}

/// Whether a volume may break at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum VolumeBreak {
    #[default]
    Auto,
    /// A break here is encouraged.
    Prefer,
    /// A break here only if no other place will do.
    Avoid,
    /// A forced break.
    Always,
}

impl VolumeBreak {
    /// Where several values meet, as Braille CSS has it: `always` forces a break,
    /// over `avoid`, which wins over `prefer`. Their order.
    pub fn and(self, other: VolumeBreak) -> VolumeBreak {
        self.max(other)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageBreak {
    #[default]
    Auto,
    Always,
    Avoid,
    /// Before a left page, with a blank page if need be.
    Left,
    /// Before a right page, with a blank page if need be.
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hyphens {
    None,
    /// At soft hyphens only.
    #[default]
    Manual,
    /// At soft hyphens, or where the language's dictionary allows in words without.
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WhiteSpace {
    /// Every sequence of white space is one space.
    #[default]
    Normal,
    /// As `Normal`, but a newline is a forced line break.
    PreLine,
    /// As `PreLine`, but spaces are not collapsed either.
    PreWrap,
    /// As `PreWrap`, but a line breaks only at a forced line break.
    Pre,
    /// As `Normal`, but a line does not break at all.
    NoWrap,
}

impl WhiteSpace {
    /// Whether a line may break other than at a forced line break.
    pub fn wraps(self) -> bool {
        !matches!(self, WhiteSpace::Pre | WhiteSpace::NoWrap)
    }
}

/// `text-indent`: how far a line is moved, and which lines are: a block's first and,
/// with `each_line`, each after a forced line break; `hanging` the others instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextIndent {
    pub cells: i32,
    pub each_line: bool,
    pub hanging: bool,
}

/// How text is translated.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum TextTransform {
    #[default]
    Auto,
    /// The text is braille already, and is not translated.
    None,
    /// Emphasis classes of the table, such as `italic`, as written in the stylesheet.
    Classes(Vec<String>),
}

impl TextTransform {
    /// The computed value of a specified one, `None` if not specified, under the
    /// computed value `parent`: `auto` is the parent's unless that is `none`, and
    /// classes come before the parent's, without duplicates.
    fn compute(specified: Option<&TextTransform>, parent: &TextTransform) -> TextTransform {
        match (specified, parent) {
            (None, parent) => parent.clone(),
            (Some(TextTransform::Auto), TextTransform::None) => TextTransform::Auto,
            (Some(TextTransform::Auto), parent) => parent.clone(),
            (Some(TextTransform::Classes(own)), TextTransform::Classes(inherited)) => {
                let mut classes = own.clone();
                for class in inherited {
                    if !classes.contains(class) {
                        classes.push(class.clone());
                    }
                }
                TextTransform::Classes(classes)
            }
            (Some(specified), _) => specified.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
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
    /// Blank lines and cells between the block's borders and its content.
    padding_top: u32,
    padding_bottom: u32,
    padding_left: u32,
    padding_right: u32,
    /// The cell of a line above the block, from `border-top`.
    border_top: Option<char>,
    /// The cell of a line below the block, from `border-bottom`.
    border_bottom: Option<char>,
    /// The cell of a line under the block's text, from `-louis-underline`.
    underline: Option<char>,
    /// Inherited.
    text_indent: TextIndent,
    /// Inherited.
    text_align: TextAlign,
    /// Inherited.
    list_style_type: ListStyleType,
    /// Inherited.
    hyphens: Hyphens,
    /// The cell that ends a hyphenated line, `None` for `auto`: the translation of a
    /// hyphen. Inherited.
    hyphenate_character: Option<char>,
    /// Inherited.
    white_space: WhiteSpace,
    /// From `xml:lang`, inherited.
    lang: Option<String>,
    page_break_before: PageBreak,
    page_break_after: PageBreak,
    volume_break_before: VolumeBreak,
    volume_break_after: VolumeBreak,
    /// `volume-break-inside: avoid`.
    avoid_volume_break_inside: bool,
    /// `break-inside: avoid`.
    avoid_break_inside: bool,
    /// Inherited; 2 if `None`.
    orphans: Option<u32>,
    /// In whole lines, inherited; 1 if `None`.
    line_height: Option<u8>,
    /// Inherited; 2 if `None`.
    widows: Option<u32>,
    /// Inherited cumulatively, as braille CSS specifies.
    text_transform: TextTransform,
    /// What a `::marker`, `::before` or `::after` holds.
    content: Content,
    /// Named strings and what they are set to.
    string_set: Vec<(String, Vec<Item>)>,
    counter_reset: Vec<(String, i32)>,
    counter_set: Vec<(String, i32)>,
    counter_increment: Vec<(String, i32)>,
    /// The named flow the element goes to, if not the book.
    flow: Option<String>,
    /// `-louis-references: volume`.
    references_in_volume: bool,
    /// The named page the element goes on, `None` for the unnamed one. Its used value,
    /// so inherited: `auto` takes the parent's.
    page: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Content {
    /// Nothing for `::before` and `::after`, the default marker for `::marker`.
    #[default]
    Normal,
    None,
    Items(Vec<Item>),
}

/// A part of `content`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    String(String),
    Attr(String),
    /// `content()`: the element's text, in `string-set` only.
    Contents,
    Counter(String, CounterStyle),
    /// A counter's name and the separator between its levels.
    Counters(String, String, CounterStyle),
    /// `target-counter(<target>, page)`.
    TargetCounter(Target, CounterStyle),
    /// `target-text(<target>)`: the text of the element it points to.
    TargetText(Target),
    /// `target-string(<target>, name)`: the named string in effect at that element.
    TargetString(Target, String),
    Leader(String),
}

/// Where a `target-counter()`, `target-text()` or `target-string()` points: an attribute's value or a URL, `#` and an id.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Attr(String),
    Url(String),
}

/// A part of generated content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Generated {
    Text(String),
    /// A number that layout knows, in this style.
    Reference(Reference, CounterStyle),
    /// Braille cells repeated to fill the line.
    Leader(String),
}

/// A number that layout knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reference {
    /// The number of the page the element with this id lands on.
    Page(String),
    /// The number of the volume.
    Volume,
    /// The number of volumes.
    Volumes,
}

/// The text parts of `parts`, joined.
fn text(parts: &[Generated]) -> String {
    parts
        .iter()
        .filter_map(|part| match part {
            Generated::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ListStyleType {
    None,
    String(String),
    Counter(CounterStyle),
}

impl Default for ListStyleType {
    fn default() -> ListStyleType {
        ListStyleType::Counter(CounterStyle::Decimal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterStyle {
    Decimal,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
    /// `•`, whatever the value; so are `Circle`, `◦`, and `Square`, `▪`.
    Disc,
    Circle,
    Square,
}

impl CounterStyle {
    fn parse(name: &str) -> Option<CounterStyle> {
        Some(match name.to_ascii_lowercase().as_str() {
            "decimal" => CounterStyle::Decimal,
            "lower-alpha" | "lower-latin" => CounterStyle::LowerAlpha,
            "upper-alpha" | "upper-latin" => CounterStyle::UpperAlpha,
            "lower-roman" => CounterStyle::LowerRoman,
            "upper-roman" => CounterStyle::UpperRoman,
            "disc" => CounterStyle::Disc,
            "circle" => CounterStyle::Circle,
            "square" => CounterStyle::Square,
            _ => return None,
        })
    }

    /// `n` in this style, or in decimal when it is out of the style's range.
    pub fn format(self, n: i32) -> String {
        let text = match self {
            CounterStyle::Decimal => None,
            CounterStyle::LowerAlpha | CounterStyle::UpperAlpha => alphabetic(n),
            CounterStyle::LowerRoman | CounterStyle::UpperRoman => roman(n),
            CounterStyle::Disc => Some("\u{2022}".into()),
            CounterStyle::Circle => Some("\u{25E6}".into()),
            CounterStyle::Square => Some("\u{25AA}".into()),
        };
        let text = text.unwrap_or_else(|| n.to_string());
        match self {
            CounterStyle::UpperAlpha | CounterStyle::UpperRoman => text.to_uppercase(),
            _ => text,
        }
    }

    /// What follows the value in a marker: a space after a symbol, `". "` after a
    /// number.
    fn suffix(self) -> &'static str {
        match self {
            CounterStyle::Disc | CounterStyle::Circle | CounterStyle::Square => " ",
            _ => ". ",
        }
    }
}

/// a, b, ..., z, aa, ab, ...; from 1.
fn alphabetic(n: i32) -> Option<String> {
    let mut n = u32::try_from(n).ok().filter(|&n| n > 0)?;
    let mut letters = Vec::new();
    while n > 0 {
        n -= 1;
        letters.push(char::from(b'a' + (n % 26) as u8));
        n /= 26;
    }
    Some(letters.iter().rev().collect())
}

/// i, ii, ..., mmmcmxcix; from 1 to 3999.
fn roman(n: i32) -> Option<String> {
    let mut n = u32::try_from(n).ok().filter(|n| (1..4000).contains(n))?;
    let numerals = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut text = String::new();
    for (value, numeral) in numerals {
        while n >= value {
            text += numeral;
            n -= value;
        }
    }
    Some(text)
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

    pub fn padding_top(&self) -> u32 {
        self.padding_top
    }

    pub fn padding_bottom(&self) -> u32 {
        self.padding_bottom
    }

    pub fn padding_left(&self) -> u32 {
        self.padding_left
    }

    pub fn padding_right(&self) -> u32 {
        self.padding_right
    }

    pub fn border_top(&self) -> Option<char> {
        self.border_top
    }

    pub fn border_bottom(&self) -> Option<char> {
        self.border_bottom
    }

    pub fn underline(&self) -> Option<char> {
        self.underline
    }

    pub fn text_indent(&self) -> TextIndent {
        self.text_indent
    }

    pub fn text_align(&self) -> TextAlign {
        self.text_align
    }

    pub fn page_break_before(&self) -> PageBreak {
        self.page_break_before
    }

    pub fn page_break_after(&self) -> PageBreak {
        self.page_break_after
    }

    pub fn volume_break_before(&self) -> VolumeBreak {
        self.volume_break_before
    }

    pub fn volume_break_after(&self) -> VolumeBreak {
        self.volume_break_after
    }

    pub fn avoid_volume_break_inside(&self) -> bool {
        self.avoid_volume_break_inside
    }

    pub fn avoid_break_inside(&self) -> bool {
        self.avoid_break_inside
    }

    /// The fewest lines of a block left at the bottom of a page.
    pub fn line_height(&self) -> u8 {
        self.line_height.unwrap_or(1)
    }

    pub fn orphans(&self) -> u32 {
        self.orphans.unwrap_or(2)
    }

    /// The fewest lines of a block carried to the top of a page.
    pub fn widows(&self) -> u32 {
        self.widows.unwrap_or(2)
    }

    pub fn hyphens(&self) -> Hyphens {
        self.hyphens
    }

    pub fn hyphenate_character(&self) -> Option<char> {
        self.hyphenate_character
    }

    pub fn white_space(&self) -> WhiteSpace {
        self.white_space
    }

    pub fn lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }

    /// The emphasis classes of the text.
    pub fn text_transform(&self) -> &[String] {
        match &self.text_transform {
            TextTransform::Classes(classes) => classes,
            _ => &[],
        }
    }

    /// Whether the text is braille already, `text-transform: none`.
    pub fn untranslated(&self) -> bool {
        self.text_transform == TextTransform::None
    }

    pub fn flow(&self) -> Option<&str> {
        self.flow.as_deref()
    }

    /// Whether the element's child blocks are left out of a volume that none of their
    /// references point into.
    pub fn references_in_volume(&self) -> bool {
        self.references_in_volume
    }

    /// The named page the element goes on, `None` for the unnamed one.
    pub fn page(&self) -> Option<&str> {
        self.page.as_deref()
    }

    /// The style an element starts from: the inherited properties of its parent, the
    /// initial values of the others.
    fn inherit(parent: &Style) -> Style {
        Style {
            text_indent: parent.text_indent,
            orphans: parent.orphans,
            line_height: parent.line_height,
            widows: parent.widows,
            text_align: parent.text_align,
            list_style_type: parent.list_style_type.clone(),
            hyphens: parent.hyphens,
            hyphenate_character: parent.hyphenate_character,
            white_space: parent.white_space,
            lang: parent.lang.clone(),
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
    /// The `margin` shorthand: top, right, bottom, left.
    Margin([u32; 4]),
    PaddingTop(u32),
    PaddingBottom(u32),
    PaddingLeft(u32),
    PaddingRight(u32),
    /// The `padding` shorthand: top, right, bottom, left.
    Padding([u32; 4]),
    /// The `border` shorthand, its left and right `none`: top, bottom.
    Border(Option<char>, Option<char>),
    BorderTop(Option<char>),
    BorderBottom(Option<char>),
    Underline(Option<char>),
    TextIndent(TextIndent),
    TextAlign(TextAlign),
    PageBreakBefore(PageBreak),
    PageBreakAfter(PageBreak),
    AvoidBreakInside(bool),
    VolumeBreakBefore(VolumeBreak),
    VolumeBreakAfter(VolumeBreak),
    AvoidVolumeBreakInside(bool),
    Flow(Option<String>),
    ReferencesInVolume(bool),
    Orphans(u32),
    LineHeight(u8),
    Widows(u32),
    TextTransform(TextTransform),
    Content(Content),
    StringSet(Vec<(String, Vec<Item>)>),
    ListStyleType(ListStyleType),
    Hyphens(Hyphens),
    /// `None` for `auto`.
    HyphenateCharacter(Option<char>),
    WhiteSpace(WhiteSpace),
    CounterReset(Vec<(String, i32)>),
    CounterSet(Vec<(String, i32)>),
    CounterIncrement(Vec<(String, i32)>),
    /// `None` for `auto`.
    Page(Option<String>),
}

impl Declaration {
    /// Its property, if it applies to blocks only and is not inherited, so that it has
    /// no effect on an inline element.
    fn block_only(&self) -> Option<&'static str> {
        Some(match self {
            Declaration::MarginTop(_) => "margin-top",
            Declaration::MarginBottom(_) => "margin-bottom",
            Declaration::MarginLeft(_) => "margin-left",
            Declaration::MarginRight(_) => "margin-right",
            Declaration::Margin(_) => "margin",
            Declaration::PaddingTop(_) => "padding-top",
            Declaration::PaddingBottom(_) => "padding-bottom",
            Declaration::PaddingLeft(_) => "padding-left",
            Declaration::PaddingRight(_) => "padding-right",
            Declaration::Padding(_) => "padding",
            Declaration::Border(..) => "border",
            Declaration::BorderTop(_) => "border-top",
            Declaration::BorderBottom(_) => "border-bottom",
            Declaration::Underline(_) => "-louis-underline",
            Declaration::PageBreakBefore(_) => "break-before",
            Declaration::PageBreakAfter(_) => "break-after",
            Declaration::AvoidBreakInside(_) => "break-inside",
            Declaration::VolumeBreakBefore(_) => "volume-break-before",
            Declaration::VolumeBreakAfter(_) => "volume-break-after",
            Declaration::AvoidVolumeBreakInside(_) => "volume-break-inside",
            _ => return None,
        })
    }

    fn parse(name: &str, value: &str) -> Option<Declaration> {
        // one to four whole numbers, as `margin` and `padding` take them
        let sides = |value: &str| {
            let values: Vec<u32> = value
                .split_whitespace()
                .map(|v| v.parse().ok())
                .collect::<Option<_>>()?;
            Some(match values[..] {
                [all] => [all; 4],
                [vertical, horizontal] => [vertical, horizontal, vertical, horizontal],
                [top, horizontal, bottom] => [top, horizontal, bottom, horizontal],
                [top, right, bottom, left] => [top, right, bottom, left],
                _ => return None,
            })
        };
        let volume_break = |value| match value {
            "auto" => Some(VolumeBreak::Auto),
            "always" => Some(VolumeBreak::Always),
            "prefer" => Some(VolumeBreak::Prefer),
            "avoid" => Some(VolumeBreak::Avoid),
            _ => None,
        };
        let page_break = |value| match value {
            "always" => Some(PageBreak::Always),
            "auto" => Some(PageBreak::Auto),
            "avoid" => Some(PageBreak::Avoid),
            "left" => Some(PageBreak::Left),
            "right" => Some(PageBreak::Right),
            _ => None,
        };
        // braille is written left to right, so a recto page is a right one
        let break_between = |value| match value {
            "auto" | "column" | "region" | "avoid-column" | "avoid-region" => Some(PageBreak::Auto),
            "page" | "always" | "all" => Some(PageBreak::Always),
            "avoid" | "avoid-page" => Some(PageBreak::Avoid),
            "left" | "verso" => Some(PageBreak::Left),
            "right" | "recto" => Some(PageBreak::Right),
            _ => None,
        };
        let lines = |value: &str| value.parse::<u32>().ok().filter(|&n| n > 0);
        // `none` or one braille cell other than the blank one.
        let border = |value: &str| match value {
            "none" => Some(None),
            _ => match value.chars().collect::<Vec<_>>()[..] {
                [cell @ '\u{2801}'..='\u{28FF}'] => Some(Some(cell)),
                _ => None,
            },
        };
        Some(match name {
            "display" => Declaration::Display(match value {
                "inline" => Display::Inline,
                "block" => Display::Block,
                "list-item" => Display::ListItem,
                "table-footer-group" => Display::TableFooterGroup,
                "none" => Display::None,
                _ => return None,
            }),
            "margin-top" => Declaration::MarginTop(value.parse().ok()?),
            "margin-bottom" => Declaration::MarginBottom(value.parse().ok()?),
            "margin-left" => Declaration::MarginLeft(value.parse().ok()?),
            "margin-right" => Declaration::MarginRight(value.parse().ok()?),
            // one to four values, as in CSS: top, right, bottom, left, a missing one
            // the same as the one across from it
            "margin" => Declaration::Margin(sides(value)?),
            "padding-top" => Declaration::PaddingTop(value.parse().ok()?),
            "padding-bottom" => Declaration::PaddingBottom(value.parse().ok()?),
            "padding-left" => Declaration::PaddingLeft(value.parse().ok()?),
            "padding-right" => Declaration::PaddingRight(value.parse().ok()?),
            "padding" => Declaration::Padding(sides(value)?),
            "border-top" => Declaration::BorderTop(border(value)?),
            "border-bottom" => Declaration::BorderBottom(border(value)?),
            // as `margin`, but only with left and right `none`: they are not drawn
            "border" => {
                let values: Vec<_> = value
                    .split_whitespace()
                    .map(border)
                    .collect::<Option<_>>()?;
                let (top, right, bottom, left) = match values[..] {
                    [all] => (all, all, all, all),
                    [vertical, horizontal] => (vertical, horizontal, vertical, horizontal),
                    [top, horizontal, bottom] => (top, horizontal, bottom, horizontal),
                    [top, right, bottom, left] => (top, right, bottom, left),
                    _ => return None,
                };
                if right.is_some() || left.is_some() {
                    return None;
                }
                Declaration::Border(top, bottom)
            }
            "-louis-underline" => Declaration::Underline(border(value)?),
            // a length, with `each-line` and `hanging` in any order, each at most once
            "text-indent" => {
                let mut indent = TextIndent::default();
                let mut cells = None;
                for word in value.split_whitespace() {
                    match word {
                        "each-line" if !indent.each_line => indent.each_line = true,
                        "hanging" if !indent.hanging => indent.hanging = true,
                        _ if cells.is_none() => cells = Some(word.parse().ok()?),
                        _ => return None,
                    }
                }
                indent.cells = cells?;
                Declaration::TextIndent(indent)
            }
            "text-align" => Declaration::TextAlign(match value {
                "left" => TextAlign::Left,
                "right" => TextAlign::Right,
                "center" => TextAlign::Center,
                _ => return None,
            }),
            "page-break-before" => Declaration::PageBreakBefore(page_break(value)?),
            "page-break-after" => Declaration::PageBreakAfter(page_break(value)?),
            "page-break-inside" => Declaration::AvoidBreakInside(match value {
                "avoid" => true,
                "auto" => false,
                _ => return None,
            }),
            // CSS Fragmentation's names, of which the page-break-* are legacy aliases;
            // the column and region values apply to nothing here, as there are neither.
            "break-before" => Declaration::PageBreakBefore(break_between(value)?),
            "break-after" => Declaration::PageBreakAfter(break_between(value)?),
            "break-inside" => Declaration::AvoidBreakInside(match value {
                "avoid" | "avoid-page" => true,
                "auto" | "avoid-column" | "avoid-region" => false,
                _ => return None,
            }),
            "volume-break-before" => Declaration::VolumeBreakBefore(volume_break(value)?),
            "volume-break-after" => Declaration::VolumeBreakAfter(volume_break(value)?),
            "volume-break-inside" => Declaration::AvoidVolumeBreakInside(match value {
                "avoid" => true,
                "auto" => false,
                _ => return None,
            }),
            "flow" => Declaration::Flow(match value {
                "normal" => None,
                name if !name.is_empty() && !name.contains(char::is_whitespace) => {
                    Some(name.to_string())
                }
                _ => return None,
            }),
            "-louis-references" => Declaration::ReferencesInVolume(match value {
                "volume" => true,
                "document" => false,
                _ => return None,
            }),
            // whole lines only: a braille page has no half lines
            "line-height" => Declaration::LineHeight(value.parse().ok().filter(|&n| n > 0)?),
            "orphans" => Declaration::Orphans(lines(value)?),
            "widows" => Declaration::Widows(lines(value)?),
            "text-transform" => Declaration::TextTransform(match value {
                "auto" => TextTransform::Auto,
                "none" => TextTransform::None,
                _ => {
                    let classes: Vec<String> = value.split_whitespace().map(String::from).collect();
                    if classes.iter().any(|c| c == "auto" || c == "none") {
                        return None;
                    }
                    TextTransform::Classes(classes)
                }
            }),
            "content" => Declaration::Content(match value {
                "normal" => Content::Normal,
                "none" => Content::None,
                _ => Content::Items(content(value, false)?),
            }),
            "string-set" => Declaration::StringSet(match value {
                "none" => Vec::new(),
                _ => string_set(value)?,
            }),
            "hyphenate-character" => Declaration::HyphenateCharacter(match value {
                "auto" => None,
                _ => match value.chars().collect::<Vec<_>>()[..] {
                    [cell @ '\u{2800}'..='\u{28FF}'] => Some(cell),
                    _ => return None,
                },
            }),
            "hyphens" => Declaration::Hyphens(match value {
                "none" => Hyphens::None,
                "manual" => Hyphens::Manual,
                "auto" => Hyphens::Auto,
                _ => return None,
            }),
            "white-space" => Declaration::WhiteSpace(match value {
                "normal" => WhiteSpace::Normal,
                "pre-line" => WhiteSpace::PreLine,
                "pre-wrap" => WhiteSpace::PreWrap,
                "pre" => WhiteSpace::Pre,
                "nowrap" => WhiteSpace::NoWrap,
                _ => return None,
            }),
            "list-style-type" => Declaration::ListStyleType(match value {
                "none" => ListStyleType::None,
                _ => match CounterStyle::parse(value) {
                    Some(counter_style) => ListStyleType::Counter(counter_style),
                    None => match content(value, false)?.as_slice() {
                        [Item::String(s)] => ListStyleType::String(s.clone()),
                        _ => return None,
                    },
                },
            }),
            "counter-reset" => Declaration::CounterReset(counters(value, 0)?),
            "page" => Declaration::Page(match value {
                "auto" => None,
                name if !name.is_empty() && !name.contains(char::is_whitespace) => {
                    Some(name.to_string())
                }
                _ => return None,
            }),
            "counter-set" => Declaration::CounterSet(counters(value, 0)?),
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
            Declaration::Margin([top, right, bottom, left]) => {
                (style.margin_top, style.margin_right) = (top, right);
                (style.margin_bottom, style.margin_left) = (bottom, left);
            }
            Declaration::PaddingTop(v) => style.padding_top = v,
            Declaration::PaddingBottom(v) => style.padding_bottom = v,
            Declaration::PaddingLeft(v) => style.padding_left = v,
            Declaration::PaddingRight(v) => style.padding_right = v,
            Declaration::Padding([top, right, bottom, left]) => {
                (style.padding_top, style.padding_right) = (top, right);
                (style.padding_bottom, style.padding_left) = (bottom, left);
            }
            Declaration::BorderTop(v) => style.border_top = v,
            Declaration::BorderBottom(v) => style.border_bottom = v,
            Declaration::Border(top, bottom) => {
                (style.border_top, style.border_bottom) = (top, bottom)
            }
            Declaration::Underline(v) => style.underline = v,
            Declaration::TextIndent(v) => style.text_indent = v,
            Declaration::TextAlign(v) => style.text_align = v,
            Declaration::PageBreakBefore(v) => style.page_break_before = v,
            Declaration::PageBreakAfter(v) => style.page_break_after = v,
            Declaration::AvoidBreakInside(v) => style.avoid_break_inside = v,
            Declaration::VolumeBreakBefore(v) => style.volume_break_before = v,
            Declaration::VolumeBreakAfter(v) => style.volume_break_after = v,
            Declaration::AvoidVolumeBreakInside(v) => style.avoid_volume_break_inside = v,
            Declaration::Flow(v) => style.flow = v,
            Declaration::ReferencesInVolume(v) => style.references_in_volume = v,
            Declaration::LineHeight(v) => style.line_height = Some(v),
            Declaration::Orphans(v) => style.orphans = Some(v),
            Declaration::Widows(v) => style.widows = Some(v),
            // combined with the parent's in `Stylesheet::compute`
            Declaration::TextTransform(_) => {}
            Declaration::Content(v) => style.content = v,
            Declaration::StringSet(v) => style.string_set = v,
            Declaration::ListStyleType(v) => style.list_style_type = v,
            Declaration::Hyphens(v) => style.hyphens = v,
            Declaration::HyphenateCharacter(v) => style.hyphenate_character = v,
            Declaration::WhiteSpace(v) => style.white_space = v,
            Declaration::CounterReset(v) => style.counter_reset = v,
            Declaration::CounterSet(v) => style.counter_set = v,
            Declaration::CounterIncrement(v) => style.counter_increment = v,
            Declaration::Page(v) => style.page = v,
        }
    }
}

/// The named strings of a `string-set` value: `name <content>, ...`.
// TODO: splits at every comma, also in quoted strings; parse with cssparser when a
// string needs one.
fn string_set(value: &str) -> Option<Vec<(String, Vec<Item>)>> {
    value
        .split(',')
        .map(|part| {
            let (name, items) = part.trim().split_once(char::is_whitespace)?;
            Some((name.to_string(), content(items, true)?))
        })
        .collect()
}

/// The parts of a `content` value: strings, `attr(name)`, `counter(name)` and
/// `counters(name, "separator")`, with an optional counter style,
/// `target-counter(attr(name) | "url", page)`, also with one, `target-text(<target>)`,
/// `target-string(<target>, name)`, `leader("cells")`, and
/// `content()` if `contents` allows it; `None` if it has anything else.
fn content(value: &str, contents: bool) -> Option<Vec<Item>> {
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
            if function == "content" && contents {
                input.expect_exhausted()?;
                return Ok(Item::Contents);
            }
            if function == "leader" {
                let pattern = input.expect_string()?.to_string();
                input.expect_exhausted()?;
                return Ok(Item::Leader(pattern));
            }
            if function.starts_with("target-") {
                let target = match input.next()?.clone() {
                    Token::QuotedString(url) => Target::Url(url.to_string()),
                    Token::Function(name) if name.eq_ignore_ascii_case("attr") => {
                        let name = input.parse_nested_block(|input| {
                            let name = input.expect_ident()?.to_string();
                            input.expect_exhausted()?;
                            Ok::<_, ParseError<()>>(name)
                        })?;
                        Target::Attr(name)
                    }
                    _ => return Err(ParseError::custom(())),
                };
                if function == "target-text" {
                    input.expect_exhausted()?;
                    return Ok(Item::TargetText(target));
                }
                input.expect_comma()?;
                if function == "target-string" {
                    let name = input.expect_ident()?.to_string();
                    input.expect_exhausted()?;
                    return Ok(Item::TargetString(target, name));
                }
                if function != "target-counter"
                    || !input.expect_ident()?.eq_ignore_ascii_case("page")
                {
                    return Err(ParseError::custom(()));
                }
                let style = match input.is_exhausted() {
                    true => CounterStyle::Decimal,
                    false => {
                        input.expect_comma()?;
                        CounterStyle::parse(input.expect_ident()?)
                            .ok_or_else(|| ParseError::custom(()))?
                    }
                };
                input.expect_exhausted()?;
                return Ok(Item::TargetCounter(target, style));
            }
            let name = input.expect_ident()?.to_string();
            let separator = match function.as_str() {
                "counters" => {
                    input.expect_comma()?;
                    Some(input.expect_string()?.to_string())
                }
                "attr" | "counter" => None,
                _ => return Err(ParseError::custom(())),
            };
            let style = match function.as_str() {
                "attr" => CounterStyle::Decimal,
                _ if input.is_exhausted() => CounterStyle::Decimal,
                _ => {
                    input.expect_comma()?;
                    CounterStyle::parse(input.expect_ident()?)
                        .ok_or_else(|| ParseError::custom(()))?
                }
            };
            input.expect_exhausted()?;
            let item = match (function.as_str(), separator) {
                ("attr", _) => Item::Attr(name),
                (_, Some(separator)) => Item::Counters(name, separator, style),
                _ => Item::Counter(name, style),
            };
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
            self.increment(name, *value, depth);
        }
        let list_item = "list-item";
        if style.display == Display::ListItem
            && !style
                .counter_increment
                .iter()
                .any(|(name, _)| name == list_item)
        {
            self.increment(list_item, 1, depth);
        }
        for (name, value) in &style.counter_set {
            match self.0.iter_mut().rev().find(|c| &c.0 == name) {
                Some(counter) => counter.1 = *value,
                None => self.0.push((name.clone(), *value, depth)),
            }
        }
    }

    fn increment(&mut self, name: &str, value: i32, depth: usize) {
        match self.0.iter_mut().rev().find(|c| c.0 == name) {
            Some(counter) => counter.1 += value,
            None => self.0.push((name.to_string(), value, depth)),
        }
    }

    fn get(&self, name: &str) -> i32 {
        self.0.iter().rev().find(|c| c.0 == name).map_or(0, |c| c.1)
    }

    /// The values of the nested counters `name`, outermost first.
    fn all(&self, name: &str) -> Vec<i32> {
        let values: Vec<_> = self.0.iter().filter(|c| c.0 == name).map(|c| c.1).collect();
        if values.is_empty() { vec![0] } else { values }
    }

    /// Drop the counters started below `depth`.
    fn end(&mut self, depth: usize) {
        self.0.retain(|c| c.2 <= depth);
    }
}

/// What `target-text()` and `target-string()` read, by the id of the element they
/// point to: the element, and the named strings in effect there, once known.
#[derive(Default)]
struct TargetValues {
    elements: HashMap<String, NodeId>,
    strings: HashMap<String, BTreeMap<String, String>>,
}

/// The text of `element`, its white space collapsed.
fn text_of(document: &Document, element: NodeId) -> String {
    let text = document.text_content(element);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The parts of `items` for `element` or a pseudo-element of it, adjacent text joined,
/// and the ids of the elements `target-text()` and `target-string()` point to.
fn resolve(
    items: &[Item],
    document: &Document,
    element: NodeId,
    counters: &Counters,
    values: &TargetValues,
) -> (Vec<Generated>, Vec<String>) {
    let attribute = |name: &str| {
        let value = dom::attribute(document, element, None, name);
        value.unwrap_or_default().to_string()
    };
    let id = |target: &Target| {
        let url = match target {
            Target::Attr(name) => attribute(name),
            Target::Url(url) => url.clone(),
        };
        url.trim_start_matches('#').to_string()
    };
    let targets = items.iter().filter_map(|item| match item {
        Item::TargetText(target) | Item::TargetString(target, _) => Some(id(target)),
        _ => None,
    });
    let targets = targets.collect();
    let parts = items.iter().map(|item| match item {
        Item::String(s) => Generated::Text(s.clone()),
        Item::Attr(name) => Generated::Text(attribute(name)),
        Item::Contents => Generated::Text(text_of(document, element)),
        Item::Counter(name, style) if name == "volume" => {
            Generated::Reference(Reference::Volume, *style)
        }
        Item::Counter(name, style) if name == "volumes" => {
            Generated::Reference(Reference::Volumes, *style)
        }
        Item::Counter(name, style) => Generated::Text(style.format(counters.get(name))),
        Item::Counters(name, separator, style) => {
            let values: Vec<_> = counters
                .all(name)
                .iter()
                .map(|&n| style.format(n))
                .collect();
            Generated::Text(values.join(separator))
        }
        Item::TargetCounter(target, style) => {
            Generated::Reference(Reference::Page(id(target)), *style)
        }
        Item::TargetText(target) => Generated::Text(
            (values.elements.get(&id(target))).map_or(String::new(), |&e| text_of(document, e)),
        ),
        Item::TargetString(target, name) => Generated::Text(
            (values.strings.get(&id(target)))
                .and_then(|strings| strings.get(name))
                .cloned()
                .unwrap_or_default(),
        ),
        Item::Leader(pattern) => Generated::Leader(pattern.clone()),
    });
    let parts = parts.fold(Vec::new(), |mut parts, part| {
        match (parts.last_mut(), part) {
            (Some(Generated::Text(last)), Generated::Text(text)) => last.push_str(&text),
            (_, Generated::Text(text)) if text.is_empty() => {}
            (_, part) => parts.push(part),
        }
        parts
    });
    (parts, targets)
}

/// The named strings in effect at each element whose id is in `ids`, its own
/// assignments included, by id: the strings set in document order up to it.
fn strings_at(
    document: &Document,
    styles: &Styles,
    ids: &BTreeSet<String>,
) -> HashMap<String, BTreeMap<String, String>> {
    let mut current = BTreeMap::new();
    let mut at = HashMap::new();
    for node in document
        .descendants(document.root())
        .filter(|&n| document.is_element(n))
    {
        current.extend(styles.strings(node).iter().cloned());
        if let Some(id) = dom::attribute(document, node, None, "id").filter(|id| ids.contains(*id))
        {
            at.insert(id.to_string(), current.clone());
        }
    }
    at
}

struct Rule {
    /// Its stylesheet, as warnings name it, and its selector as written, for `unused`.
    source: String,
    /// Where it comes in the stylesheets, imported ones included.
    position: usize,
    selector: Selector<Impl>,
    declarations: Vec<(Declaration, bool)>,
}

/// A parsed stylesheet: its style rules ordered by specificity and then source order,
/// and its page.
pub struct Stylesheet {
    rules: Vec<Rule>,
    page: Page,
    /// The named pages, those of `@page` rules with a name or that volumes' areas name.
    named: BTreeMap<String, Page>,
    volumes: Volumes,
    /// The contents lists to generate.
    contents: Vec<Contents>,
}

impl Stylesheet {
    /// Parse `css`, read from `path`, with the sheets it imports, which `load` reads,
    /// its media queries evaluated for `layout`; with a warning for everything that is
    /// dropped.
    pub fn parse(
        css: &str,
        path: &Path,
        layout: Layout,
        load: &mut css::Load,
    ) -> (Stylesheet, Vec<String>) {
        let (style_rules, page_rules, mut warnings) = css::parse(css, path, layout, load);
        let mut rules = Vec::new();
        for rule in style_rules {
            let declarations: Vec<_> = rule
                .declarations()
                .iter()
                .filter_map(|d| match Declaration::parse(d.name(), d.value()) {
                    Some(declaration) => Some((declaration, d.important())),
                    None => {
                        warnings.push(format!(
                            "{}{}: unsupported declaration {}: {}",
                            rule.sheet(),
                            rule.source(),
                            d.name(),
                            d.value()
                        ));
                        None
                    }
                })
                .collect();
            let position = rules.len();
            rules.extend(rule.selectors().iter().cloned().map(|selector| Rule {
                source: format!("{}{}", rule.sheet(), selector.to_css_string()),
                position,
                selector,
                declarations: declarations.clone(),
            }));
        }
        rules.sort_by_key(|rule| rule.selector.specificity());
        let (page, page_warnings) = Page::from_rules(&page_rules, None);
        warnings.extend(page_warnings);
        let (volumes, volume_warnings) = Volumes::from_rules(&page_rules);
        warnings.extend(volume_warnings);
        let (contents, contents_warnings) = contents::from_rules(&page_rules);
        warnings.extend(contents_warnings);
        // The pages that volumes' areas or elements name, those with an `@page` rule of
        // their own: the others are the page of `@page`. Their warnings are those of
        // `page`'s rules and of their own.
        let ruled = page_rules
            .iter()
            .filter(|rule| rule.name() == "page")
            .filter_map(|rule| rule.prelude().split(':').next())
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let names: BTreeSet<&str> = volumes.page_names().chain(ruled).collect();
        let named = names
            .into_iter()
            .map(|name| {
                (
                    name.to_string(),
                    Page::from_rules(&page_rules, Some(name)).0,
                )
            })
            .collect();
        let stylesheet = Stylesheet {
            rules,
            page,
            named,
            volumes,
            contents,
        };
        (stylesheet, warnings)
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// The page named `name`, the page of `@page` for none.
    pub fn page_named(&self, name: Option<&str>) -> &Page {
        name.and_then(|name| self.named.get(name))
            .unwrap_or(&self.page)
    }

    pub fn volumes(&self) -> &Volumes {
        &self.volumes
    }

    pub fn contents(&self) -> &[Contents] {
        &self.contents
    }

    /// The names of the elements of `document` that no rule's selector matches, a
    /// pseudo-element's included, with how many there are, leaving out those inside an
    /// element that is not displayed.
    pub fn unmatched(&self, document: &Document, styles: &Styles) -> BTreeMap<String, usize> {
        let mut unmatched = BTreeMap::new();
        for element in displayed(document, styles) {
            if !self
                .rules
                .iter()
                .any(|rule| css::matches(&rule.selector, document, element))
            {
                let name = document.node_name(element).unwrap_or_default();
                *unmatched.entry(name.to_string()).or_insert(0) += 1;
            }
        }
        unmatched
    }

    /// A warning for each declaration of a rule that has no effect on the elements the
    /// rule matches, with their number: one that applies to blocks only, on an inline
    /// element or pseudo-element, and `content` on an element. The rule is named as
    /// in `unused`; elements not displayed are left out, and inherited properties,
    /// which an inline element passes on to the blocks inside it.
    pub fn ineffective(&self, document: &Document, styles: &Styles) -> Vec<String> {
        // The number of elements for each rule, by its position and place among the
        // rules, and each of its declarations.
        let mut counts: BTreeMap<(usize, usize, usize), usize> = BTreeMap::new();
        for element in displayed(document, styles) {
            for (k, rule) in self.rules.iter().enumerate() {
                if !css::matches(&rule.selector, document, element) {
                    continue;
                }
                let pseudo = rule.selector.pseudo_element().copied();
                let inline = match pseudo {
                    None => styles.of(element, None).display() == Display::Inline,
                    // a marker is inline whatever its display, as in the box tree
                    Some(PseudoElement::Marker) => true,
                    Some(pseudo) => styles
                        .pseudo_elements
                        .get(&(element, pseudo))
                        .is_some_and(|(style, _)| style.display() == Display::Inline),
                };
                for (d, (declaration, _)) in rule.declarations.iter().enumerate() {
                    let content =
                        pseudo.is_none() && matches!(declaration, Declaration::Content(_));
                    if content || inline && declaration.block_only().is_some() {
                        *counts.entry((rule.position, k, d)).or_insert(0) += 1;
                    }
                }
            }
        }
        counts
            .into_iter()
            .map(|((_, k, d), count)| {
                let rule = &self.rules[k];
                let elements = if count == 1 { "element" } else { "elements" };
                match rule.declarations[d].0.block_only() {
                    Some(property) => format!(
                        "{}: {property} has no effect on inline elements ({count} {elements})",
                        rule.source
                    ),
                    None => format!(
                        "{}: content has no effect on elements, only on ::before, ::after \
                         and ::marker ({count} {elements})",
                        rule.source
                    ),
                }
            })
            .collect()
    }

    /// The selectors of the rules that match no element of `document`, each with its
    /// stylesheet as warnings name it, in the order of the stylesheets.
    pub fn unused(&self, document: &Document) -> Vec<&str> {
        let elements = elements(document);
        let mut unused: Vec<&Rule> = self
            .rules
            .iter()
            .filter(|rule| {
                !elements
                    .iter()
                    .any(|&element| css::matches(&rule.selector, document, element))
            })
            .collect();
        unused.sort_by_key(|rule| rule.position);
        unused.iter().map(|rule| rule.source.as_str()).collect()
    }

    /// The rules with no declarations, none written or every one dropped, that match
    /// elements of `document` no other rule gives a declaration, so that the elements
    /// count as matched although they get nothing: each with its stylesheet as warnings
    /// name it and the number of such elements, in the order of the stylesheets.
    pub fn empty(&self, document: &Document) -> Vec<String> {
        let mut elements = elements(document);
        elements.retain(|&element| {
            !self.rules.iter().any(|rule| {
                !rule.declarations.is_empty() && css::matches(&rule.selector, document, element)
            })
        });
        let mut empty: Vec<(&Rule, usize)> = self
            .rules
            .iter()
            .filter(|rule| rule.declarations.is_empty())
            .map(|rule| {
                let matching = elements
                    .iter()
                    .filter(|&&element| css::matches(&rule.selector, document, element));
                (rule, matching.count())
            })
            .filter(|&(_, count)| count > 0)
            .collect();
        empty.sort_by_key(|(rule, _)| rule.position);
        empty
            .into_iter()
            .map(|(rule, count)| {
                let elements = if count == 1 { "element" } else { "elements" };
                format!("{} has no declarations ({count} {elements})", rule.source)
            })
            .collect()
    }

    /// The style of `element`, or of its pseudo-element `pseudo`, inheriting from
    /// `parent`.
    fn compute(
        &self,
        document: &Document,
        element: NodeId,
        pseudo: Option<PseudoElement>,
        parent: &Style,
    ) -> Style {
        let matching: Vec<_> = self
            .rules
            .iter()
            .filter(|rule| rule.selector.pseudo_element().copied() == pseudo)
            .filter(|rule| css::matches(&rule.selector, document, element))
            .flat_map(|rule| &rule.declarations)
            .collect();
        let mut style = Style::inherit(parent);
        if pseudo.is_none()
            && let Some(lang) = dom::lang(document, element)
        {
            style.lang = Some(lang.to_string());
        }
        let mut text_transform = None;
        for important in [false, true] {
            for (declaration, _) in matching.iter().filter(|(_, i)| *i == important) {
                if let Declaration::TextTransform(specified) = declaration {
                    text_transform = Some(specified);
                }
                declaration.apply(&mut style);
            }
        }
        style.text_transform = TextTransform::compute(text_transform, &parent.text_transform);
        // `auto` is the page of the nearest ancestor with a name
        if style.page.is_none() {
            style.page = parent.page.clone();
        }
        style
    }
}

/// The elements of `document` that are displayed: all but those with `display: none`
/// and what is inside them.
/// Every element of `document`, the root first.
fn elements(document: &Document) -> Vec<NodeId> {
    let root = dom::root_element(document);
    std::iter::once(root)
        .chain(document.descendants(root))
        .filter(|&node| document.is_element(node))
        .collect()
}

fn displayed(document: &Document, styles: &Styles) -> Vec<NodeId> {
    let mut displayed = Vec::new();
    let mut elements = vec![dom::root_element(document)];
    while let Some(element) = elements.pop() {
        if styles.of(element, None).display() != Display::None {
            displayed.push(element);
            elements.extend(
                document
                    .children(element)
                    .filter(|&c| document.is_element(c)),
            );
        }
    }
    displayed
}

/// The computed style of every element of a document, and of the pseudo-elements
/// that have content.
pub struct Styles {
    // Hash maps, as a `NodeId` is not in document order; elsewhere maps and sets are
    // B-trees, whose order makes warnings come out the same every time.
    elements: HashMap<NodeId, Style>,
    pseudo_elements: HashMap<(NodeId, PseudoElement), (Style, Vec<Generated>)>,
    /// The named strings each element sets.
    strings: HashMap<NodeId, Vec<(String, String)>>,
    /// The ids that references point to.
    targets: BTreeSet<String>,
    /// The elements that references point to, with their id.
    target_ids: HashMap<NodeId, String>,
    /// Those of them that no element has.
    missing: Vec<String>,
}

impl Styles {
    pub fn compute(document: &Document, stylesheet: &Stylesheet) -> Styles {
        struct Walk<'s> {
            document: &'s Document,
            stylesheet: &'s Stylesheet,
            values: &'s TargetValues,
            styles: Styles,
            counters: Counters,
            /// The ids `target-string()` points to.
            string_targets: BTreeSet<String>,
        }

        impl Walk<'_> {
            fn element(&mut self, node: NodeId, parent: &Style, depth: usize) {
                let style = self.stylesheet.compute(self.document, node, None, parent);
                if style.display == Display::None {
                    self.strings(node, &style);
                    // not counted: count the subtree on a copy that is dropped
                    let counters = self.counters.clone();
                    self.children(node, &style, depth);
                    self.counters = counters;
                } else {
                    self.counters.apply(&style, depth);
                    self.strings(node, &style);
                    if style.display == Display::ListItem {
                        self.pseudo(node, PseudoElement::Marker, &style, depth);
                    }
                    self.pseudo(node, PseudoElement::Before, &style, depth);
                    self.children(node, &style, depth);
                    self.pseudo(node, PseudoElement::After, &style, depth);
                    self.counters.end(depth);
                }
                self.styles.elements.insert(node, style);
            }

            fn strings(&mut self, node: NodeId, style: &Style) {
                if style.string_set.is_empty() {
                    return;
                }
                let strings = style.string_set.iter().map(|(name, items)| {
                    let (parts, _) =
                        resolve(items, self.document, node, &self.counters, self.values);
                    (name.clone(), text(&parts))
                });
                self.styles.strings.insert(node, strings.collect());
            }

            fn children(&mut self, node: NodeId, style: &Style, depth: usize) {
                let document = self.document;
                for child in document.children(node).filter(|&c| document.is_element(c)) {
                    self.element(child, style, depth + 1);
                }
            }

            fn pseudo(
                &mut self,
                node: NodeId,
                pseudo: PseudoElement,
                parent: &Style,
                depth: usize,
            ) {
                let style = (self.stylesheet).compute(self.document, node, Some(pseudo), parent);
                let marker = match &style.list_style_type {
                    ListStyleType::None => vec![],
                    ListStyleType::String(s) => vec![Item::String(s.clone())],
                    ListStyleType::Counter(counter_style) => vec![
                        Item::Counter("list-item".into(), *counter_style),
                        Item::String(counter_style.suffix().into()),
                    ],
                };
                let items = match (&style.content, pseudo) {
                    (Content::Items(items), _) => items.as_slice(),
                    (Content::Normal, PseudoElement::Marker) if !marker.is_empty() => &marker,
                    _ => return,
                };
                if style.display != Display::None {
                    self.counters.apply(&style, depth + 1);
                }
                let (parts, read) =
                    resolve(items, self.document, node, &self.counters, self.values);
                let targets = parts.iter().filter_map(|part| match part {
                    Generated::Reference(Reference::Page(id), _) => Some(id.clone()),
                    _ => None,
                });
                // The ids of `target-text()` come along when there is a `target-string()`:
                // knowing the strings at them too costs only a lookup.
                if items
                    .iter()
                    .any(|item| matches!(item, Item::TargetString(..)))
                {
                    self.string_targets.extend(read.iter().cloned());
                }
                self.styles.targets.extend(targets.chain(read));
                self.styles
                    .pseudo_elements
                    .insert((node, pseudo), (style, parts));
            }
        }

        let run = |values: &TargetValues| {
            let mut walk = Walk {
                document,
                stylesheet,
                values,
                styles: Styles {
                    elements: HashMap::new(),
                    pseudo_elements: HashMap::new(),
                    strings: HashMap::new(),
                    targets: BTreeSet::new(),
                    target_ids: HashMap::new(),
                    missing: Vec::new(),
                },
                counters: Counters::default(),
                string_targets: BTreeSet::new(),
            };
            walk.element(dom::root_element(document), &Style::default(), 0);
            (walk.styles, walk.string_targets)
        };
        let elements = document.descendants(document.root()).filter_map(|node| {
            Some((
                dom::attribute(document, node, None, "id")?.to_string(),
                node,
            ))
        });
        let mut values = TargetValues {
            elements: elements.collect(),
            strings: HashMap::new(),
        };
        // A `target-string()` may point to an element further on, whose strings the
        // walk has not reached: walk again, knowing the strings at every target.
        let (mut styles, string_targets) = run(&values);
        if !string_targets.is_empty() {
            values.strings = strings_at(document, &styles, &string_targets);
            styles = run(&values).0;
        }
        styles.target_ids = document
            .descendants(document.root())
            .filter_map(|node| Some((node, dom::attribute(document, node, None, "id")?)))
            .filter(|(_, id)| styles.targets.contains(*id))
            .map(|(node, id)| (node, id.to_string()))
            .collect();
        let found: BTreeSet<&String> = styles.target_ids.values().collect();
        styles.missing = styles
            .targets
            .iter()
            .filter(|id| !found.contains(id))
            .cloned()
            .collect();
        styles
    }

    /// The id of `element` if a reference points to it.
    pub fn target(&self, element: NodeId) -> Option<&str> {
        self.target_ids.get(&element).map(String::as_str)
    }

    /// The ids that references point to but no element has.
    pub fn missing_targets(&self) -> &[String] {
        &self.missing
    }

    /// The named strings `element` sets, in order.
    pub fn strings(&self, element: NodeId) -> &[(String, String)] {
        self.strings.get(&element).map_or(&[], Vec::as_slice)
    }

    pub fn get(&self, element: NodeId) -> &Style {
        &self.elements[&element]
    }

    /// The style and content of a pseudo-element of `element`, if it has content.
    pub fn pseudo(&self, element: NodeId, pseudo: PseudoElement) -> Option<(&Style, &[Generated])> {
        let (style, parts) = self.pseudo_elements.get(&(element, pseudo))?;
        Some((style, parts))
    }

    /// The style of `element`, or of its pseudo-element `pseudo`.
    pub fn of(&self, element: NodeId, pseudo: Option<PseudoElement>) -> &Style {
        match pseudo {
            Some(pseudo) => &self.pseudo_elements[&(element, pseudo)].0,
            None => self.get(element),
        }
    }

    #[cfg(test)]
    /// The elements with the computed values that differ from the initial ones, and
    /// text collapsed and shortened, one per line. Below `display: none` only the
    /// element itself.
    pub fn dump(&self, document: &Document) -> String {
        self.dump_node(document, dom::root_element(document), 0)
    }

    #[cfg(test)]
    fn dump_node(&self, document: &Document, node: NodeId, depth: usize) -> String {
        let indent = "  ".repeat(depth);
        if document.is_element(node) {
            let style = self.get(node);
            let children: String = match style.display {
                Display::None => String::new(),
                _ => document
                    .children(node)
                    .map(|child| self.dump_node(document, child, depth + 1))
                    .collect(),
            };
            let pseudo = |pseudo: PseudoElement| match self.pseudo(node, pseudo) {
                Some((style, parts)) => format!(
                    "{indent}  {}{}{} {:?}\n",
                    label(document, node),
                    name(pseudo),
                    describe(style),
                    show(parts)
                ),
                None => String::new(),
            };
            format!("{indent}{}{}\n", label(document, node), describe(style))
                + &pseudo(PseudoElement::Marker)
                + &pseudo(PseudoElement::Before)
                + &children
                + &pseudo(PseudoElement::After)
        } else if let Some(text) = dom::text(document, node) {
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
        PseudoElement::Marker => "::marker",
        PseudoElement::Before => "::before",
        PseudoElement::After => "::after",
    }
}

/// The name and classes of the element `element` of `document`, such as `li.a.b`.
pub fn label(document: &Document, element: NodeId) -> String {
    let classes = dom::attribute(document, element, None, "class")
        .into_iter()
        .flat_map(str::split_whitespace);
    let name = document.node_name(element).unwrap_or_default();
    classes.fold(name.to_string(), |label, class| label + "." + class)
}

#[cfg(test)]
/// Generated content as text, references as `<page #id>`, leaders as `<leader ⠄>`.
pub fn show(parts: &[Generated]) -> String {
    parts
        .iter()
        .map(|part| match part {
            Generated::Text(text) => text.clone(),
            Generated::Reference(Reference::Page(id), _) => format!("<page #{id}>"),
            Generated::Reference(Reference::Volume, _) => "<volume>".to_string(),
            Generated::Reference(Reference::Volumes, _) => "<volumes>".to_string(),
            Generated::Leader(pattern) => format!("<leader {pattern}>"),
        })
        .collect()
}

#[cfg(test)]
/// ` {display: block; ...}` for the values that differ from the initial ones.
fn describe(style: &Style) -> String {
    let initial = Style::default();
    let mut parts = Vec::new();
    if style.display != initial.display {
        let display = match style.display {
            Display::ListItem => "list-item".to_string(),
            Display::TableFooterGroup => "table-footer-group".to_string(),
            display => format!("{display:?}").to_lowercase(),
        };
        parts.push(format!("display: {display}"));
    }
    for (name, value) in [
        ("margin-top", style.margin_top),
        ("margin-bottom", style.margin_bottom),
        ("margin-left", style.margin_left),
        ("margin-right", style.margin_right),
        ("padding-top", style.padding_top),
        ("padding-bottom", style.padding_bottom),
        ("padding-left", style.padding_left),
        ("padding-right", style.padding_right),
    ] {
        if value != 0 {
            parts.push(format!("{name}: {value}"));
        }
    }
    for (name, value) in [
        ("border-top", style.border_top),
        ("border-bottom", style.border_bottom),
        ("-louis-underline", style.underline),
    ] {
        if let Some(cell) = value {
            parts.push(format!("{name}: {cell}"));
        }
    }
    let indent = style.text_indent;
    if indent != TextIndent::default() {
        let each_line = if indent.each_line { " each-line" } else { "" };
        let hanging = if indent.hanging { " hanging" } else { "" };
        parts.push(format!("text-indent: {}{each_line}{hanging}", indent.cells));
    }
    if style.hyphens != initial.hyphens {
        parts.push(format!("hyphens: {:?}", style.hyphens).to_lowercase());
    }
    if let Some(cell) = style.hyphenate_character {
        parts.push(format!("hyphenate-character: {cell}"));
    }
    match style.white_space {
        WhiteSpace::Normal => {}
        WhiteSpace::PreLine => parts.push("white-space: pre-line".to_string()),
        WhiteSpace::PreWrap => parts.push("white-space: pre-wrap".to_string()),
        WhiteSpace::Pre => parts.push("white-space: pre".to_string()),
        WhiteSpace::NoWrap => parts.push("white-space: nowrap".to_string()),
    }
    if style.text_align != initial.text_align {
        parts.push(format!("text-align: {:?}", style.text_align).to_lowercase());
    }
    for (name, value) in [
        ("break-before", style.page_break_before),
        ("break-after", style.page_break_after),
    ] {
        let keyword = match value {
            PageBreak::Auto => continue,
            PageBreak::Always => "page",
            PageBreak::Avoid => "avoid",
            PageBreak::Left => "left",
            PageBreak::Right => "right",
        };
        parts.push(format!("{name}: {keyword}"));
    }
    if style.avoid_break_inside {
        parts.push("break-inside: avoid".into());
    }
    for (name, value) in [
        ("volume-break-before", style.volume_break_before),
        ("volume-break-after", style.volume_break_after),
    ] {
        if value != VolumeBreak::Auto {
            parts.push(format!("{name}: {value:?}").to_lowercase());
        }
    }
    if style.avoid_volume_break_inside {
        parts.push("volume-break-inside: avoid".into());
    }
    if let Some(page) = &style.page {
        parts.push(format!("page: {page}"));
    }
    if let Some(flow) = &style.flow {
        parts.push(format!("flow: {flow}"));
    }
    if style.references_in_volume {
        parts.push("-louis-references: volume".into());
    }
    if let Some(value) = style.line_height {
        parts.push(format!("line-height: {value}"));
    }
    for (name, value) in [("orphans", style.orphans), ("widows", style.widows)] {
        if let Some(value) = value {
            parts.push(format!("{name}: {value}"));
        }
    }
    match &style.text_transform {
        TextTransform::Auto => {}
        TextTransform::None => parts.push("text-transform: none".to_string()),
        TextTransform::Classes(classes) => {
            parts.push(format!("text-transform: {}", classes.join(" ")))
        }
    }
    for (name, counters) in [
        ("counter-reset", &style.counter_reset),
        ("counter-set", &style.counter_set),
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
    use super::*;

    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/style", |_, document, styles, _| {
            styles.dump(document)
        });
    }

    #[test]
    fn coverage() {
        let document = dom::parse(
            "<doc><h>A</h><p>B <em>c</em></p><p>D</p><note>E</note>\
             <head><meta/><meta/></head></doc>",
        )
        .unwrap();
        let stylesheet = |css: &str| {
            let layout = Layout::Paged;
            let (stylesheet, _) =
                Stylesheet::parse(css, Path::new("style.css"), layout, &mut |_| {
                    Err("no imports".to_string())
                });
            stylesheet
        };
        let unmatched = |css: &str| {
            let stylesheet = stylesheet(css);
            let styles = Styles::compute(&document, &stylesheet);
            let names = stylesheet.unmatched(&document, &styles);
            names.into_iter().collect::<Vec<_>>()
        };
        let named = |names: &[(&str, usize)]| {
            names
                .iter()
                .map(|&(name, count)| (name.to_string(), count))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            unmatched(""),
            named(&[
                ("doc", 1),
                ("em", 1),
                ("h", 1),
                ("head", 1),
                ("meta", 2),
                ("note", 1),
                ("p", 2)
            ])
        );
        // a pseudo-element's selector counts; a hidden element's content is left out
        assert_eq!(
            unmatched("p { display: block } h::before { content: '#' } head { display: none }"),
            named(&[("doc", 1), ("em", 1), ("note", 1)])
        );
        // unused rules in the order written, whatever their specificity, a
        // pseudo-element's selector by its element, each selector of a list by itself
        let css = "doc p.x, em { display: block } \
                   h::after, x::before { content: '#' } \
                   p { display: block } meta { display: none } note > x { display: none }";
        assert_eq!(
            stylesheet(css).unused(&document),
            vec!["doc p.x", "x::before", "note > x"]
        );
        // declarations with no effect: a block's on an inline element or
        // pseudo-element, content on an element; not an inherited property, nor on
        // an element not displayed
        let css = "p { display: block; margin-left: 2 } \
                   em, note { margin-left: 1; text-align: center; page-break-before: always } \
                   p { content: 'x' } h::before { content: '#'; margin-top: 1 } \
                   head { display: none; margin-top: 1 } meta { margin-top: 1 }";
        let ineffective_sheet = stylesheet(css);
        let styles = Styles::compute(&document, &ineffective_sheet);
        assert_eq!(
            ineffective_sheet.ineffective(&document, &styles),
            vec![
                "em: margin-left has no effect on inline elements (1 element)",
                "em: break-before has no effect on inline elements (1 element)",
                "note: margin-left has no effect on inline elements (1 element)",
                "note: break-before has no effect on inline elements (1 element)",
                "p: content has no effect on elements, only on ::before, ::after and ::marker \
                 (2 elements)",
                "h::before: margin-top has no effect on inline elements (1 element)",
            ]
        );
        // rules with no declarations, also when every one is dropped, that match an
        // element, in the order written; not one that matches none
        let css = "p { display: block } meta {} em, h { display: flex } x {}";
        assert_eq!(
            stylesheet(css).empty(&document),
            vec![
                "meta has no declarations (2 elements)",
                "em has no declarations (1 element)",
                "h has no declarations (1 element)",
            ]
        );
        // an element another rule gives a declaration is not counted
        let css = "p {} em {} p:first-of-type, doc > p > em { display: block }";
        assert_eq!(
            stylesheet(css).empty(&document),
            vec!["p has no declarations (1 element)"]
        );
    }
}
