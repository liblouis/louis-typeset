//! Times whole runs of the program, on generated HTML: `cargo bench --bench typeset`.
//! The program is run rather than its stages called, as there is no library to call.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const RUNS: usize = 10;

/// Sentences with what makes work for German grade 2: contractions, capitals, numbers,
/// emphasis and words long enough to hyphenate.
const SENTENCES: [&str; 7] = [
    "Die Bibliothek öffnet morgens um 9 Uhr und schliesst abends um 18.30 Uhr.",
    "Zwischen den <em>alten Häusern</em> spielten Kinder, während es langsam dunkel wurde.",
    "«Haben Sie die Eisenbahnfahrkarten schon gekauft?», fragte die Schaffnerin freundlich.",
    "Niemand wusste, weshalb der Brückenbauingenieur so plötzlich abgereist war.",
    "Im Jahr 1897 zählte das Dorf 412 Einwohner, die meisten davon Landwirtschaftsarbeiter.",
    "Sie las <i>noch einmal</i>, was auf dem Zettel stand, und schüttelte den Kopf.",
    "Der Regen hatte aufgehört; über dem See lag eine merkwürdige Stille.",
];

/// A book, for which the stylesheet makes a contents list, whose page numbers take more
/// than one layout.
fn book(chapters: usize) -> String {
    let text: String = (1..=chapters)
        .map(|c| {
            // from three to seven sentences, starting with another each time
            let paragraphs: String = (0..40)
                .map(|p| {
                    let sentences = SENTENCES.iter().cycle().skip((c + p) % 7).take(3 + p % 5);
                    let text: Vec<&str> = sentences.copied().collect();
                    format!("<p>{}</p>\n", text.join(" "))
                })
                .collect();
            format!("<h2>Kapitel {c}</h2>\n{paragraphs}")
        })
        .collect();
    format!(
        "<!DOCTYPE html>\n<html lang=\"de\"><head><title>Buch</title></head>\n\
         <body><h1>Buch</h1>\n{text}</body></html>\n"
    )
}

/// The time of one run of the program.
fn run(input: &Path, options: &[&str]) -> Duration {
    let mut command = Command::new(env!("CARGO_BIN_EXE_louis-typeset"));
    command
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_remove("LOUIS_TABLE_PATH")
        .args(["--table", "de-g2.ctb", "--css", "css/verwandlung.css"])
        .args(options)
        .arg(input)
        .stdout(Stdio::null());
    let start = Instant::now();
    // takes the warnings, which are not of interest unless the run fails
    let output = command.output().unwrap();
    let time = start.elapsed();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    time
}

fn main() {
    // The start, such as reading the tables, weighs most in the one chapter; the longer
    // books show how the time grows with the length.
    let cases: [(&str, usize, &[&str]); 4] = [
        ("1 chapter, paged", 1, &[]),
        ("10 chapters, paged", 10, &[]),
        ("10 chapters, continuous", 10, &["--layout", "continuous"]),
        ("20 chapters, paged", 20, &[]),
    ];
    println!("{:<25} {:>10} {:>10}", "", "fastest", "median");
    for (name, chapters, options) in cases {
        let input = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{chapters}.html"));
        std::fs::write(&input, book(chapters)).unwrap();
        let mut times: Vec<Duration> = (0..RUNS).map(|_| run(&input, options)).collect();
        times.sort();
        let ms = |time: Duration| format!("{:.1} ms", time.as_secs_f64() * 1000.0);
        println!(
            "{name:<25} {:>10} {:>10}",
            ms(times[0]),
            ms(times[RUNS / 2])
        );
    }
}
