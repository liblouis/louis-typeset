//! Fixture tests: each directory under a fixture root holds `input.xml`, `style.css`
//! and `expected.txt`. The expected text is the stylesheet's warnings, each prefixed
//! `warning: `, then what the stage under test prints. A stage may read more files
//! from the fixture's directory. With `BLESS` set in the environment, the actual
//! output is written to `expected.txt` instead of compared.

use std::path::Path;

use roxmltree::Document;

use crate::style::{Styles, Stylesheet};

pub fn run(root: &str, stage: impl Fn(&Path, &Document, &Styles) -> String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(root);
    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "no fixtures in {}", root.display());
    for dir in dirs {
        let read = |name| std::fs::read_to_string(dir.join(name)).unwrap();
        let (xml, css, expected) = (read("input.xml"), read("style.css"), read("expected.txt"));
        let document = Document::parse(&xml).unwrap();
        let (stylesheet, warnings) = Stylesheet::parse(&css);
        let mut actual: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
        actual += &stage(&dir, &document, &Styles::compute(&document, &stylesheet));
        if std::env::var_os("BLESS").is_some() {
            std::fs::write(dir.join("expected.txt"), &actual).unwrap();
        } else {
            assert_eq!(actual, expected, "fixture {}", dir.display());
        }
    }
}

/// Braille ASCII, as in BRF, for the six-dot cells U+2800 to U+283F.
const ASCII: &str = " A1B'K2L@CIF/MSP\"E3H9O6R^DJG>NTQ,*5<-U8V.%[$+X!&;:4\\0Z7(_?W]#Y)=";

/// `text` with its braille in braille ASCII and each line ending with `|`, so that
/// expected output reads as text and shows where lines end.
pub fn ascii(text: &str) -> String {
    text.lines()
        .map(|line| {
            let line: String = line
                .chars()
                .map(|c| match (c as u32).checked_sub(0x2800) {
                    Some(dots) if dots < 64 => ASCII.as_bytes()[dots as usize] as char,
                    _ => c,
                })
                .collect();
            line + "|\n"
        })
        .collect()
}
