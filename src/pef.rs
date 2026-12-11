//! PEF (Portable Embosser Format, version 2008-1): the pages as one volume of one
//! section, single- or double-sided as the page is. Lines are Unicode braille already, as PEF rows are; a blank
//! line is an empty row.

use crate::page::Page;

/// The PEF document of `pages`, identified by `identifier`.
pub fn pef(pages: &[Vec<String>], page: &Page, identifier: &str) -> String {
    let pages: String = pages
        .iter()
        .map(|lines| {
            let rows: String = lines
                .iter()
                .map(|line| match line.is_empty() {
                    true => "          <row/>\n".to_string(),
                    false => format!("          <row>{line}</row>\n"),
                })
                .collect();
            format!("        <page>\n{rows}        </page>\n")
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<pef version="2008-1" xmlns="http://www.daisy.org/ns/2008/pef">
  <head>
    <meta xmlns:dc="http://purl.org/dc/elements/1.1/">
      <dc:format>application/x-pef+xml</dc:format>
      <dc:identifier>{}</dc:identifier>
    </meta>
  </head>
  <body>
    <volume cols="{}" rows="{}" rowgap="0" duplex="{}">
      <section>
{pages}      </section>
    </volume>
  </body>
</pef>
"#,
        escape(identifier),
        page.width(),
        page.height(),
        page.duplex(),
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_pages() {
        let (stylesheet, _) = crate::style::Stylesheet::parse("@page { size: 3 2 }");
        let page = stylesheet.page();
        let pages = vec![
            vec!["⠁⠀⠃".to_string(), String::new()],
            vec!["⠉".to_string(), String::new()],
        ];
        let expected = r#"<?xml version="1.0" encoding="UTF-8"?>
<pef version="2008-1" xmlns="http://www.daisy.org/ns/2008/pef">
  <head>
    <meta xmlns:dc="http://purl.org/dc/elements/1.1/">
      <dc:format>application/x-pef+xml</dc:format>
      <dc:identifier>a&lt;b&amp;c</dc:identifier>
    </meta>
  </head>
  <body>
    <volume cols="3" rows="2" rowgap="0" duplex="false">
      <section>
        <page>
          <row>⠁⠀⠃</row>
          <row/>
        </page>
        <page>
          <row>⠉</row>
          <row/>
        </page>
      </section>
    </volume>
  </body>
</pef>
"#;
        assert_eq!(pef(&pages, page, "a<b&c"), expected);
    }
}
