//! Pages: the `@page` rule, and the lines of the flow cut into pages.
//!
//! `@page` supports `size: <width> <height>` in cells and lines (40 25 if not given),
//! `margin-top` and `margin-bottom` in lines, and the margin boxes `@top-left`,
//! `@top-center`, `@top-right`, `@bottom-left`, `@bottom-center` and `@bottom-right`
//! with `content: counter(page)`: the page number, in the first line of the top margin
//! or the last line of the bottom margin. simplecss skips at-rules, so `@page` is
//! read here from the stylesheet's text.
//!
//! A page ends when its body is full or at a forced page break. Blank lines at the top
//! of a page are dropped after a page that ended full, and kept after a forced break,
//! as CSS keeps margins at forced breaks only.

use simplecss::DeclarationTokenizer;

use crate::flow::{BLANK, Line};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    width: usize,
    height: usize,
    margin_top: usize,
    margin_bottom: usize,
    number: Option<NumberBox>,
}

/// Where the page number goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NumberBox {
    top: bool,
    align: Align,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Center,
    Right,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            width: 40,
            height: 25,
            margin_top: 0,
            margin_bottom: 0,
            number: None,
        }
    }
}

impl Page {
    /// The width of a page in cells.
    pub fn width(&self) -> usize {
        self.width
    }

    /// The height of a page in lines.
    pub fn height(&self) -> usize {
        self.height
    }

    /// The `@page` rules of `css`, later declarations winning, with a warning for
    /// everything not supported.
    pub fn parse(css: &str) -> (Page, Vec<String>) {
        let css = strip_comments(css);
        let mut page = Page::default();
        let mut warnings = Vec::new();
        let mut rest = css.as_str();
        while let Some(at) = rest.find("@page") {
            rest = &rest[at + "@page".len()..];
            let Some((prelude, body, after)) = block(rest) else {
                warnings.push("@page: no { } block".to_string());
                break;
            };
            rest = after;
            if !prelude.trim().is_empty() {
                warnings.push(format!(
                    "@page {}: page selectors are not supported",
                    prelude.trim()
                ));
                continue;
            }
            page.read_body(body, &mut warnings);
        }
        for (margin, side) in [(page.margin_top, true), (page.margin_bottom, false)] {
            if margin == 0 && page.number.is_some_and(|n| n.top == side) {
                let name = if side { "margin-top" } else { "margin-bottom" };
                warnings.push(format!("@page: the page number has no room, {name} is 0"));
            }
        }
        (page, warnings)
    }

    fn read_body(&mut self, body: &str, warnings: &mut Vec<String>) {
        // Margin boxes, then the declarations around them.
        let mut declarations = String::new();
        let mut rest = body;
        while let Some(at) = rest.find('@') {
            declarations += &rest[..at];
            let Some((name, inner, after)) = block(&rest[at + 1..]) else {
                warnings.push("@page: margin box without { } block".to_string());
                return;
            };
            rest = after;
            self.read_margin_box(name.trim(), inner, warnings);
        }
        declarations += rest;

        for d in DeclarationTokenizer::from(declarations.as_str()) {
            let lines = || d.value.parse::<usize>().ok();
            match (
                d.name,
                d.value.split_whitespace().collect::<Vec<_>>().as_slice(),
            ) {
                ("size", [width, height])
                    if width.parse::<usize>().is_ok() && height.parse::<usize>().is_ok() =>
                {
                    self.width = width.parse().unwrap();
                    self.height = height.parse().unwrap();
                }
                ("margin-top", _) if lines().is_some() => self.margin_top = lines().unwrap(),
                ("margin-bottom", _) if lines().is_some() => self.margin_bottom = lines().unwrap(),
                _ => warnings.push(format!(
                    "@page: unsupported declaration {}: {}",
                    d.name, d.value
                )),
            }
        }
    }

    fn read_margin_box(&mut self, name: &str, body: &str, warnings: &mut Vec<String>) {
        let position = match name {
            "top-left" => (true, Align::Left),
            "top-center" => (true, Align::Center),
            "top-right" => (true, Align::Right),
            "bottom-left" => (false, Align::Left),
            "bottom-center" => (false, Align::Center),
            "bottom-right" => (false, Align::Right),
            _ => {
                warnings.push(format!("@page: unsupported margin box @{name}"));
                return;
            }
        };
        for d in DeclarationTokenizer::from(body) {
            match (d.name, d.value) {
                ("content", "counter(page)") => {
                    self.number = Some(NumberBox {
                        top: position.0,
                        align: position.1,
                    })
                }
                _ => warnings.push(format!(
                    "@{name}: unsupported declaration {}: {}",
                    d.name, d.value
                )),
            }
        }
    }

    fn body_height(&self) -> usize {
        self.height
            .saturating_sub(self.margin_top + self.margin_bottom)
            .max(1)
    }
}

/// `text` without its `/* */` comments.
fn strip_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out += &rest[..start];
        rest = rest[start + 2..]
            .find("*/")
            .map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out + rest
}

/// `text` as what comes before its first `{`, what is inside the matching `}`, and
/// what follows it.
fn block(text: &str) -> Option<(&str, &str, &str)> {
    let open = text.find('{')?;
    let mut depth = 0;
    for (i, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            let close = open + i;
            return Some((&text[..open], &text[open + 1..close], &text[close + 1..]));
        }
    }
    None
}

/// The lines cut into pages of `page.height` lines each, with the page number,
/// translated by `number`, in its margin box.
pub fn paginate(lines: &[Line], page: &Page, number: impl Fn(usize) -> String) -> Vec<Vec<String>> {
    let mut bodies: Vec<Vec<&str>> = Vec::new();
    let mut body: Vec<&str> = Vec::new();
    let mut forced = true;
    for line in lines {
        match line {
            Line::PageBreak => {
                // Empty when blank lines after a full page were dropped.
                if !body.is_empty() {
                    bodies.push(std::mem::take(&mut body));
                }
                forced = true;
            }
            Line::Text(text) => {
                if body.len() == page.body_height() {
                    bodies.push(std::mem::take(&mut body));
                    forced = false;
                }
                if !(body.is_empty() && !forced && text.is_empty()) {
                    body.push(text);
                }
            }
        }
    }
    if !body.is_empty() {
        bodies.push(body);
    }

    bodies
        .into_iter()
        .enumerate()
        .map(|(i, body)| {
            let number_line = |top: bool| match page.number {
                Some(n) if n.top == top => place(&number(i + 1), n.align, page.width),
                _ => String::new(),
            };
            let top = (0..page.margin_top).map(|row| match row {
                0 => number_line(true),
                _ => String::new(),
            });
            let bottom = (0..page.margin_bottom).map(|row| match row + 1 == page.margin_bottom {
                true => number_line(false),
                false => String::new(),
            });
            let padding = page.body_height() - body.len();
            top.chain(body.into_iter().map(String::from))
                .chain(std::iter::repeat_n(String::new(), padding))
                .chain(bottom)
                .collect()
        })
        .collect()
}

fn place(cells: &str, align: Align, width: usize) -> String {
    let free = width.saturating_sub(cells.chars().count());
    let pad = match align {
        Align::Left => 0,
        Align::Center => free / 2,
        Align::Right => free,
    };
    std::iter::repeat_n(BLANK, pad)
        .chain(cells.chars())
        .collect()
}

/// The pages, each line as it is, pages separated by a form feed.
pub fn dump(pages: &[Vec<String>]) -> String {
    let pages: Vec<String> = pages.iter().map(|page| page.join("\n") + "\n").collect();
    pages.join("\u{c}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::Block;
    use crate::flow::flow;
    use crate::translate::translate;
    use louis::{Direction, Translator};

    /// The `@page` warnings, then each page after a `--- page` line, in braille ASCII
    /// with each line ending in `|`. Each fixture also holds `table.utb`.
    #[test]
    fn fixtures() {
        crate::fixtures::run("tests/page", |dir, document, styles| {
            let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
            let (page, warnings) = Page::parse(&read("style.css"));
            let translator =
                Translator::from_table_source(&read("table.utb"), Direction::Forward).unwrap();
            let (block, _) = translate(Block::build(document, styles), styles, &translator);
            let lines = flow(&block, styles, page.width());
            let pages = paginate(&lines, &page, |n| translator.translate(&n.to_string()));
            let warnings: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
            let pages: String = pages
                .iter()
                .map(|lines| {
                    let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
                    "--- page\n".to_string() + &crate::fixtures::ascii(&lines)
                })
                .collect();
            warnings + &pages
        });
    }
}
