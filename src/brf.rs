//! BRF: the pages in a braille encoding, by default braille ASCII, each line ending in
//! CR LF and each page in a form feed, all volumes in one file; or the lines of a
//! continuous layout, with no form feeds.

use louis::Encoder;

use crate::page::Volume;

/// The volumes as BRF in `encoder`'s encoding, and how many cells it has no character
/// for, which stay Unicode braille. Double-sided, a volume of an odd number of pages
/// gets a blank page, so the next one starts on a new sheet.
pub fn brf(volumes: &[Volume], duplex: bool, encoder: &Encoder) -> (String, usize) {
    let page = |lines: &Vec<String>| lines_brf(lines, encoder) + "\u{c}";
    let volume = |(k, pages): (usize, &Volume)| {
        let blank = duplex && pages.len() % 2 == 1 && k + 1 < volumes.len();
        pages.iter().map(page).collect::<String>() + if blank { "\u{c}" } else { "" }
    };
    let brf: String = volumes.iter().enumerate().map(volume).collect();
    let undefined = undefined(&brf);
    (brf, undefined)
}

/// The lines of a continuous layout as BRF in `encoder`'s encoding, and how many cells
/// it has no character for.
pub fn continuous(lines: &[String], encoder: &Encoder) -> (String, usize) {
    let brf = lines_brf(lines, encoder);
    let undefined = undefined(&brf);
    (brf, undefined)
}

/// Each line in `encoder`'s encoding, ending in CR LF.
fn lines_brf(lines: &[String], encoder: &Encoder) -> String {
    let lines = lines
        .iter()
        .map(|line| encoder.encode(line).trim_end().to_string() + "\r\n");
    lines.collect()
}

/// The number of cells in `brf` left as Unicode braille.
fn undefined(brf: &str) -> usize {
    brf.chars()
        .filter(|c| ('\u{2800}'..='\u{28ff}').contains(c))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use louis::BrailleEncoding;

    #[test]
    fn pages_and_volumes() {
        let encoding =
            BrailleEncoding::from_table_source("display \\s 0\ndisplay A 1\ndisplay B 12\n");
        let encoder = encoding.unwrap().encoder();
        let page = |line: &str| vec![line.to_string(), "⠀⠀".to_string()];
        let volumes = vec![vec![page("⠁⠃⠀")], vec![page("⠉")]];
        let simplex = "AB\r\n\r\n\u{c}⠉\r\n\r\n\u{c}".to_string();
        assert_eq!(brf(&volumes, false, &encoder), (simplex, 1));
        let (duplex, _) = brf(&volumes, true, &encoder);
        assert_eq!(duplex, "AB\r\n\r\n\u{c}\u{c}⠉\r\n\r\n\u{c}");
        let lines = ["⠁⠃⠀".to_string(), "⠉".to_string()];
        assert_eq!(continuous(&lines, &encoder), ("AB\r\n⠉\r\n".to_string(), 1));
    }
}
