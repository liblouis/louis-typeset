//! louis-typeset: lay out XML or HTML into paged braille according to braille CSS.
//! See doc/Architecture.md.

mod boxes;
mod brf;
mod contents;
mod css;
mod dom;
#[cfg(test)]
mod fixtures;
mod flow;
mod page;
mod pef;
mod style;
mod translate;
mod volume;

use std::process::ExitCode;

use clap::Parser;
use css::Layout;
use louis::{BrailleEncoding, BundledTables, Direction, TableProvider, Translator};
use style::{Styles, Stylesheet};

/// Lay out XML or HTML into paged braille according to braille CSS.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Translation tables, looked up in LOUIS_TABLE_PATH, or if that is not set in the
    /// current directory and then in the liblouis tables that come with louis-typeset
    #[arg(long, required = true, value_delimiter = ',')]
    table: Vec<String>,
    /// Braille CSS stylesheet
    #[arg(long)]
    css: String,
    /// Input format [default: html for a .html or .htm file, else xml]
    #[arg(short = 'I', long, value_enum)]
    input_format: Option<InputFormat>,
    /// Output format [default: from the extension of --output (.pef, .brf),
    /// else unicode]
    #[arg(short = 'O', long, value_enum)]
    output_format: Option<Format>,
    /// Write to this file instead of standard output
    #[arg(short, long)]
    output: Option<String>,
    /// Braille encoding for BRF: a liblouis display table (`.dis`) saying which
    /// characters stand for the braille cells, looked up as --table is
    #[arg(long, default_value = "en-us-brf.dis")]
    braille_encoding: String,
    /// Emboss both sides of the paper: odd pages are right pages, even ones left pages
    #[arg(long)]
    duplex: bool,
    /// How the braille is laid out: on pages, or as one stream of lines
    #[arg(long, value_enum, default_value_t = Layout::Paged)]
    layout: Layout,
    /// Cells per line of the continuous layout, as many as the display has [default: 40]
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    cells_per_line: Option<u16>,
    /// List on standard error the elements no rule of the stylesheet matches, by name,
    /// the rules that match no element or have no declarations, and the declarations
    /// that have no effect, to see what a stylesheet does not cover yet and which of
    /// its selectors are mistaken
    #[arg(long)]
    coverage: bool,
    /// XML or HTML document; - or none for standard input
    #[arg(default_value = "-", hide_default_value = true)]
    input: String,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum InputFormat {
    /// XML, XHTML included, parsed strictly
    Xml,
    /// HTML, parsed as the HTML standard says, repairing what is malformed
    Html,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Format {
    /// PEF
    Pef,
    /// BRF
    Brf,
    /// Lines of Unicode braille, pages separated by form feeds
    Unicode,
}

/// The tables used without a `LOUIS_TABLE_PATH`: those in the current directory, then the
/// bundled ones. With one, a table that isn't on it is an error, not silently another table
/// of the same name, as in louis-rs's `louis`.
struct DefaultTables;

impl TableProvider for DefaultTables {
    fn table(&self, name: &str) -> Option<String> {
        if std::path::Path::new(name).exists() {
            // not the bundled table of the same name if the file cannot be read
            std::fs::read_to_string(name).ok()
        } else {
            BundledTables.table(name)
        }
    }
}

/// The cells per line of a continuous layout if not given.
const CELLS_PER_LINE: u16 = 40;

/// Options that go only with the other layout, or a format it cannot have.
fn check(args: &Args, format: Format) -> Result<(), String> {
    match args.layout {
        Layout::Paged if args.cells_per_line.is_some() => {
            Err("--cells-per-line goes only with --layout continuous".to_string())
        }
        Layout::Continuous if args.duplex => {
            Err("--duplex goes only with --layout paged".to_string())
        }
        Layout::Continuous if matches!(format, Format::Pef) => {
            Err("PEF has pages: use --layout paged, or BRF or Unicode braille".to_string())
        }
        _ => Ok(()),
    }
}

fn run(args: &Args) -> Result<(), String> {
    let read = |path: &str| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let extension = args
        .output
        .as_deref()
        .and_then(|path| std::path::Path::new(path).extension())
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    let format = args.output_format.unwrap_or(match extension.as_deref() {
        Some("pef") => Format::Pef,
        Some("brf") => Format::Brf,
        _ => Format::Unicode,
    });
    check(args, format)?;

    let bundled = std::env::var_os("LOUIS_TABLE_PATH").is_none();
    let translator = if bundled {
        Translator::with_provider(&args.table, Direction::Forward, &DefaultTables)
    } else {
        Translator::new(&args.table, Direction::Forward)
    }
    .map_err(|e| format!("{}: {e}", args.table.join(",")))?;

    let css = read(&args.css)?;
    let css_path = std::path::Path::new(&args.css);
    let (stylesheet, warnings) = Stylesheet::parse(&css, css_path, args.layout, &mut |path| {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    });
    let page = &stylesheet.page().clone().with_duplex(args.duplex);
    for warning in warnings {
        eprintln!("{}: {warning}", args.css);
    }

    let stdin = args.input == "-";
    let name = if stdin { "standard input" } else { &args.input };
    let input = if stdin {
        std::io::read_to_string(std::io::stdin()).map_err(|e| format!("{name}: {e}"))?
    } else {
        read(&args.input)?
    };
    let html = match args.input_format {
        Some(format) => matches!(format, InputFormat::Html),
        None => std::path::Path::new(&args.input)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm")),
    };
    let document = if html {
        dom::parse_html(&input)
    } else {
        dom::parse(&input).map_err(|e| format!("{name}: {e}"))?
    };
    let (document, contents_warnings) = contents::generate(document, stylesheet.contents());

    let styles = Styles::compute(&document, &stylesheet);
    if args.coverage {
        for (element, count) in stylesheet.unmatched(&document, &styles) {
            let elements = if count == 1 { "element" } else { "elements" };
            eprintln!("{name}: no rule matches {element} ({count} {elements})");
        }
        for selector in stylesheet.unused(&document) {
            eprintln!("{}: {selector} matches no element", args.css);
        }
        for warning in stylesheet.empty(&document) {
            eprintln!("{}: {warning}", args.css);
        }
        for warning in stylesheet.ineffective(&document, &styles) {
            eprintln!("{}: {warning}", args.css);
        }
    }
    // A continuous layout is one volume of one page with no end.
    let (pages, warnings) = match args.layout {
        Layout::Paged => page::typeset(&document, &styles, &stylesheet, &translator, args.duplex),
        Layout::Continuous => {
            let cells_per_line = args.cells_per_line.unwrap_or(CELLS_PER_LINE).into();
            let (lines, warnings) =
                page::continuous(&document, &styles, &stylesheet, &translator, cells_per_line);
            (vec![vec![lines]], warnings)
        }
    };
    for warning in contents_warnings.into_iter().chain(warnings) {
        eprintln!("{name}: {warning}");
    }
    let output = match format {
        Format::Unicode => page::dump(&pages),
        Format::Brf => {
            let encoding = if bundled {
                BrailleEncoding::with_provider(&args.braille_encoding, &DefaultTables)
            } else {
                BrailleEncoding::new(&args.braille_encoding)
            }
            .map_err(|e| format!("{}: {e}", args.braille_encoding))?;
            let encoder = encoding.encoder();
            let (brf, undefined) = match args.layout {
                Layout::Paged => brf::brf(&pages, args.duplex, &encoder),
                Layout::Continuous => brf::continuous(&pages.concat().concat(), &encoder),
            };
            if undefined > 0 {
                eprintln!(
                    "{}: {undefined} cells not in {}, left as Unicode braille",
                    args.input, args.braille_encoding
                );
            }
            brf
        }
        Format::Pef => {
            let identifier = std::path::Path::new(&args.input)
                .file_name()
                .map_or(args.input.clone(), |name| {
                    name.to_string_lossy().into_owned()
                });
            pef::pef(&pages, page, &identifier)
        }
    };
    match &args.output {
        Some(path) => std::fs::write(path, output).map_err(|e| format!("{path}: {e}"))?,
        None => print!("{output}"),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_in_the_current_directory_comes_before_the_bundled_ones() {
        // any file will do: tests run in the directory of the crate
        assert_eq!(
            DefaultTables.table("Cargo.toml").as_deref(),
            Some(include_str!("../Cargo.toml"))
        );
        assert!(DefaultTables.table("en-us-g2.ctb").is_some());
        // there, but cannot be read as a file
        assert_eq!(DefaultTables.table("src"), None);
    }
}
