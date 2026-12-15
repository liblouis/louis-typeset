//! louis-typeset: lay out XML into paged braille according to braille CSS.
//! See doc/Architecture.md.

mod boxes;
mod brf;
mod css;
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
use louis::{BrailleEncoding, Direction, Translator};
use style::{Styles, Stylesheet};

/// Lay out XML into paged braille according to braille CSS.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// Translation tables, looked up in LOUIS_TABLE_PATH
    #[arg(long, required = true, value_delimiter = ',')]
    table: Vec<String>,
    /// Braille CSS stylesheet
    #[arg(long)]
    css: String,
    /// Output format [default: from the extension of --output (.pef, .brf),
    /// else unicode]
    #[arg(short = 'O', long, value_enum)]
    output_format: Option<Format>,
    /// Write to this file instead of standard output
    #[arg(short, long)]
    output: Option<String>,
    /// Braille encoding for BRF: a liblouis display table (`.dis`) saying which
    /// characters stand for the braille cells, looked up in LOUIS_TABLE_PATH
    #[arg(long, default_value = "en-us-brf.dis")]
    braille_encoding: String,
    /// Emboss both sides of the paper: odd pages are right pages, even ones left pages
    #[arg(long)]
    duplex: bool,
    /// XML document
    input: String,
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

fn run(args: &Args) -> Result<(), String> {
    let read = |path: &str| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));

    let translator = Translator::new(&args.table, Direction::Forward)
        .map_err(|e| format!("{}: {e}", args.table.join(",")))?;

    let css = read(&args.css)?;
    let (stylesheet, warnings) =
        Stylesheet::parse(&css, std::path::Path::new(&args.css), &mut |path| {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        });
    let page = &stylesheet.page().clone().with_duplex(args.duplex);
    for warning in warnings {
        eprintln!("{}: {warning}", args.css);
    }

    let xml = read(&args.input)?;
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(&xml, options)
        .map_err(|e| format!("{}: {e}", args.input))?;

    let styles = Styles::compute(&document, &stylesheet);
    let (pages, warnings) =
        page::typeset(&document, &styles, &stylesheet, &translator, args.duplex);
    for warning in warnings {
        eprintln!("{}: {warning}", args.input);
    }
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
    let output = match format {
        Format::Unicode => page::dump(&pages),
        Format::Brf => {
            let encoding = BrailleEncoding::new(&args.braille_encoding)
                .map_err(|e| format!("{}: {e}", args.braille_encoding))?;
            let (brf, undefined) = brf::brf(&pages, args.duplex, &encoding.encoder());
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
