//! Fixture tests: each directory under a fixture root holds `input.xml` (or
//! `input.html`, parsed as HTML), `style.css` and `expected.txt`. The expected text
//! is the warnings of the stylesheet and of generating contents lists, each prefixed
//! `warning: `, then what the stage under test prints. A stage may read more files
//! from the fixture's directory.
//!
//! A fixture may also hold `fixture.toml`, its [`Settings`]: the command line's options
//! it runs with, named as there without the dashes, and `known-failure`, saying why its
//! `expected.txt` is not met yet: output louis-typeset should give, written by hand
//! before the feature exists.
//!
//! Every fixture runs. One whose output differs gets it in `actual.txt` next to
//! `expected.txt`, to compare; the test then fails naming them all, except the known
//! failures, which fail it once they pass instead, so that the marker is removed. With
//! `BLESS` set in the environment, the output is written to `expected.txt` instead,
//! except for the known failures.

use std::path::{Path, PathBuf};

use xmloxide::Document;

use crate::css::Layout;
use crate::style::{Styles, Stylesheet};

/// A fixture's `fixture.toml`; without one, the defaults.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Settings {
    /// As `--duplex`: double-sided.
    pub duplex: bool,
    /// As `--layout`: `"paged"` or `"continuous"`.
    pub layout: Layout,
    /// As `--cells-per-line`, for a continuous layout: 40 if not given.
    pub cells_per_line: Option<u16>,
    /// Why `expected.txt` is not met yet, such as an issue.
    pub known_failure: Option<String>,
}

fn settings(dir: &Path) -> Settings {
    match std::fs::read_to_string(dir.join("fixture.toml")) {
        Ok(text) => {
            toml::from_str(&text).unwrap_or_else(|e| panic!("{}/fixture.toml: {e}", dir.display()))
        }
        Err(_) => Settings::default(),
    }
}

pub fn run(root: &str, stage: impl Fn(&Path, &Document, &Styles, &Settings) -> String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(root);
    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "no fixtures in {}", root.display());
    // Each fixture's output, whether it is the expected one, and whether it is a known
    // failure.
    let outputs: Vec<(&PathBuf, String, bool, bool)> = dirs
        .iter()
        .map(|dir| {
            let read = |name| std::fs::read_to_string(dir.join(name));
            let css = read("style.css").unwrap();
            let document = match read("input.html") {
                Ok(html) => crate::dom::parse_html(&html),
                Err(_) => crate::dom::parse(&read("input.xml").unwrap()).unwrap(),
            };
            let settings = settings(dir);
            let (stylesheet, mut warnings) = Stylesheet::parse(
                &css,
                Path::new("style.css"),
                settings.layout,
                &mut load(dir),
            );
            let (document, contents_warnings) =
                crate::contents::generate(document, stylesheet.contents());
            warnings.extend(contents_warnings);
            let warnings: String = warnings.iter().map(|w| format!("warning: {w}\n")).collect();
            let styles = Styles::compute(&document, &stylesheet);
            let actual = warnings + &stage(dir, &document, &styles, &settings);
            let same = read("expected.txt").is_ok_and(|expected| expected == actual);
            (dir, actual, same, settings.known_failure.is_some())
        })
        .collect();

    let bless = std::env::var_os("BLESS").is_some();
    for (dir, actual, same, known_failure) in &outputs {
        // An actual.txt from an earlier run is stale either way.
        let _ = std::fs::remove_file(dir.join("actual.txt"));
        match (bless && !known_failure, same) {
            (true, _) => std::fs::write(dir.join("expected.txt"), actual).unwrap(),
            (false, false) => std::fs::write(dir.join("actual.txt"), actual).unwrap(),
            (false, true) => {}
        }
    }
    let names = |wanted: &dyn Fn(bool, bool) -> bool| -> Vec<String> {
        outputs
            .iter()
            .filter(|(_, _, same, known_failure)| wanted(*same, *known_failure))
            .map(|(dir, ..)| dir.display().to_string())
            .collect()
    };
    let failed = names(&|same, known_failure| !bless && !same && !known_failure);
    let passing = names(&|same, known_failure| same && known_failure);
    let report = |dirs: &[String], what: &str| match dirs {
        [] => String::new(),
        _ => format!("{} {what} in:\n  {}\n", dirs.len(), dirs.join("\n  ")),
    };
    let message = report(
        &failed,
        "fixture(s) differ, actual.txt next to expected.txt",
    ) + &report(
        &passing,
        "known failure(s) pass, remove known-failure from fixture.toml",
    );
    assert!(message.is_empty(), "{message}");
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
