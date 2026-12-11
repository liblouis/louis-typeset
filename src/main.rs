//! louis-typeset: lay out XML into paged braille according to braille CSS.
//! See PLAN.md. M4: print the lines of braille.

mod boxes;
#[cfg(test)]
mod fixtures;
mod flow;
mod style;
mod translate;

use std::process::ExitCode;

use boxes::Block;
use clap::Parser;
use louis::{Direction, Translator};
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
    /// XML document
    input: String,
}

fn run(args: &Args) -> Result<(), String> {
    let read = |path: &str| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));

    let translator = Translator::new(&args.table, Direction::Forward)
        .map_err(|e| format!("{}: {e}", args.table.join(",")))?;

    let css = read(&args.css)?;
    let (stylesheet, warnings) = Stylesheet::parse(&css);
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
    let (block, warnings) =
        translate::translate(Block::build(&document, &styles), &styles, &translator);
    for warning in warnings {
        eprintln!("{}: {warning}", args.input);
    }
    // ponytail: fixed width until M5 reads it from @page
    print!("{}", flow::dump(&flow::flow(&block, &styles, 40)));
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
