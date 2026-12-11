//! Fixture tests: each directory under a fixture root holds `input.xml`, `style.css`
//! and `expected.txt`. The expected text is the stylesheet's warnings, each prefixed
//! `warning: `, then what the stage under test prints.

use std::path::Path;

use roxmltree::Document;

use crate::style::{Styles, Stylesheet};

pub fn run(root: &str, stage: impl Fn(&Document, &Styles) -> String) {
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
        actual += &stage(&document, &Styles::compute(&document, &stylesheet));
        assert_eq!(actual, expected, "fixture {}", dir.display());
    }
}
