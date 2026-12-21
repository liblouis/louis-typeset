//! PEF (Portable Embosser Format, version 2008-1): each volume of pages as a volume
//! of one section, single- or double-sided as the page is. Lines are Unicode braille already, as PEF rows are; a blank
//! line is an empty row.

use crate::page::{Page, Volume};

/// The PEF document of `pages`, identified by `identifier`.
pub fn pef(volumes: &[Volume], page: &Page, identifier: &str) -> String {
    let page_xml = |lines: &Vec<String>| {
        let rows: String = lines
            .iter()
            .map(|line| match line.is_empty() {
                true => "          <row/>\n".to_string(),
                false => format!("          <row>{line}</row>\n"),
            })
            .collect();
        format!("        <page>\n{rows}        </page>\n")
    };
    let volumes: String = volumes
        .iter()
        .map(|pages| {
            let pages: String = pages.iter().map(page_xml).collect();
            format!(
                "    <volume cols=\"{}\" rows=\"{}\" rowgap=\"0\" duplex=\"{}\">\n      <section>\n{pages}      </section>\n    </volume>\n",
                page.width(),
                page.height(),
                page.duplex(),
            )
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
{volumes}  </body>
</pef>
"#,
        escape(identifier),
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
    use crate::css::Layout;
    use crate::style::Stylesheet;

    #[test]
    fn two_pages() {
        let (stylesheet, _) = Stylesheet::parse(
            "@page { size: 3 2 }",
            std::path::Path::new(""),
            Layout::Paged,
            &mut |_| Err(String::new()),
        );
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
        assert_eq!(pef(&[pages], page, "a<b&c"), expected);
    }
}
