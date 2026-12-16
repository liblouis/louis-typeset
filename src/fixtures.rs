//! Fixture tests: each directory under a fixture root holds `input.xml` (or
//! `input.html`, parsed as HTML), `style.css` and `expected.txt`. The expected text
//! is the warnings of the stylesheet and of generating contents lists, each prefixed
//! `warning: `, then what the stage under test prints. A stage may read more files
//! from the fixture's directory.
//!
//! Every fixture runs. One whose output differs gets it in `actual.txt` next to
//! `expected.txt`, to compare; the test then fails naming them all. With `BLESS` set
//! in the environment, the output is written to `expected.txt` instead.

use std::path::{Path, PathBuf};

use xmloxide::Document;

use crate::style::{Styles, Stylesheet};

pub fn run(root: &str, stage: impl Fn(&Path, &Document, &Styles) -> String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(root);
    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "no fixtures in {}", root.display());
    // Each fixture's output, and whether it is the expected one.
    let outputs: Vec<(&PathBuf, String, bool)> = dirs
        .iter()
        .map(|dir| {
            let read = |name| std::fs::read_to_string(dir.join(name));
            let css = read("style.css").unwrap();
            let document = match read("input.html") {
                Ok(html) => crate::dom::parse_html(&html),
                Err(_) => crate::dom::parse(&read("input.xml").unwrap()).unwrap(),
            };
            let (stylesheet, mut warnings) =
                Stylesheet::parse(&css, Path::new("style.css"), &mut load(dir));
            let (document, contents_warnings) =
                crate::contents::generate(document, stylesheet.contents());
            warnings.extend(contents_warnings);
            let warnings: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
            let actual =
                warnings + &stage(dir, &document, &Styles::compute(&document, &stylesheet));
            let same = read("expected.txt").is_ok_and(|expected| expected == actual);
            (dir, actual, same)
        })
        .collect();

    let bless = std::env::var_os("BLESS").is_some();
    for (dir, actual, same) in &outputs {
        // An actual.txt from an earlier run is stale either way.
        let _ = std::fs::remove_file(dir.join("actual.txt"));
        match (bless, same) {
            (true, _) => std::fs::write(dir.join("expected.txt"), actual).unwrap(),
            (false, false) => std::fs::write(dir.join("actual.txt"), actual).unwrap(),
            (false, true) => {}
        }
    }
    let failed: Vec<String> = outputs
        .iter()
        .filter(|(_, _, same)| !bless && !same)
        .map(|(dir, ..)| dir.display().to_string())
        .collect();
    assert!(
        failed.is_empty(),
        "{} fixture(s) differ, actual.txt next to expected.txt in:\n  {}",
        failed.len(),
        failed.join("\n  ")
    );
}

/// Reads the sheets a fixture's `style.css` imports from the fixture's directory.
pub fn load(dir: &Path) -> impl FnMut(&Path) -> Result<String, String> {
    move |path| std::fs::read_to_string(dir.join(path)).map_err(|e| e.to_string())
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
