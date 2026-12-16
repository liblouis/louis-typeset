# Braille layout engines compared

Three open-source engines lay out documents into paged braille with liblouis or louis-rs
translation: [liblouisutdml](https://github.com/liblouis/liblouisutdml), the
[DAISY Pipeline](https://daisy.github.io/pipeline/) with its formatter Dotify, and
louis-typeset. Dotify is compared as the Pipeline uses it, braille CSS to OBFL to Dotify:
on its own it reads OBFL, which is a format for programs to write rather than people.
Commercial tools are left out.

The table was compiled in December 2026 from the sources, not by running the tools:
liblouisutdml at its commit of 2026-11-27 (last release 2.12.0) with its manual
`doc/liblouisutdml.texi`, the DAISY Pipeline at its commit of 2026-09-04 (release 1.15.5)
with its Dotify fork, and louis-typeset at its commit of 2026-12-16 (last release 0.1.0,
which lacks some of what is listed; see the [changelog](../CHANGELOG.md)). ✓ means
supported, ~ partly supported, – not supported; the notes below the table say what
"partly" means.

## Features

| Feature | liblouisutdml | DAISY Pipeline + Dotify | louis-typeset |
|---|---|---|---|
| **Basics** | | | |
| Language | C, with Java bindings | Java, XProc and XSLT; CLI in Go | Rust |
| Licence | LGPL-3.0+ (library), GPL-3.0+ (`file2brl`) | LGPL-3.0 (Pipeline), LGPL-2.1 (Dotify) | LGPL-2.1+ |
| Maintenance | low activity, mostly CI; a few fixes in late 2026 | active, regular releases | new (0.1.0, December 2026) |
| Interfaces | CLI (`file2brl`), C library | CLI, web service, Java client | CLI |
| **Input** | | | |
| DTBook | ✓ | ✓ | ✓ |
| HTML | ✓ | ✓ | ✓ HTML5 and XHTML |
| EPUB 3 | – | ✓ | – [1] |
| Other XML | ✓ DocBook, ODF, Word XML and others, by semantic-action files | ✓ ZedAI; OBFL directly | ~ [1] |
| Configuration | `.cfg` files and semantic-action files mapping elements to styles | braille CSS (also Sass), formatting standards such as BANA's | braille CSS, with base stylesheets for DTBook and HTML, and BANA's formats in part [11] |
| **Translation** | | | |
| Translator | liblouis | liblouis, or Dotify's own | louis-rs (liblouis tables) |
| Contractions across inline elements | ✓ | ✓ | ✓ |
| Emphasis | ~ [2] | ✓ | ✓ any emphasis class of the table |
| Computer braille | ✓ | ✓ | ✓ with the table's own `comp6` rules |
| Table per element | ~ by table file name (`changetable`) | ~ by `text-transform` and `@text-transform` | – |
| Table by `xml:lang` | – | – (the document's language only) | – |
| **Lines** | | | |
| Hyphenation | ✓ liblouis hyphenation tables | ✓ libhyphen or liblouis, by language | ✓ TeX patterns, by `xml:lang` [3] |
| Alignment, margins, indents | ✓ | ✓ | ✓ |
| Leaders | ✓ in the generated contents only | ✓ | ✓ |
| Lines above and below a block (underlined headings, box lines) | ✓ `topBoxline`, `bottomBoxline` per style | ✓ `border-*`, `-obfl-underline` | ~ `border-top`, `border-bottom`, `-louis-underline` |
| **Pages** | | | |
| Page size | ✓ | ✓ | ✓ |
| Running headers and footers | ✓ | ✓ margin boxes, named strings | ✓ margin boxes, named strings |
| Braille page numbers | ✓ | ✓ | ✓ |
| Text on the page number's line | ✓ top and bottom | ✓ bottom | ✓ bottom [5] |
| Print page numbers | ✓ with continuation letters and ranges | ✓ | ✓ [4] |
| Double-sided | ✓ | ✓ also saddle stitch | ✓ |
| Keeps, orphans, widows | ✓ | ✓ | ✓ |
| **Volumes** | | | |
| Splitting into volumes | – [6] | ✓ by cost | ✓ fewest volumes, then fewest mid-chapter starts, then even |
| Minimum volume length | – | ~ [7] | ✓ |
| Front and back matter per volume | – | ✓ `@begin`, `@end` | ✓ `@begin`, `@end` |
| Contents per volume | – | ✓ `-obfl-toc-range` | ✓ `-louis-references` |
| **References** | | | |
| Page references | – | ✓ `target-counter()` | ✓ `target-counter()` |
| Generated contents list | ✓ from headings | ✓ from headings | ✓ from headings, `@-louis-contents` [8] |
| Footnotes | – | ✓ | – |
| Endnotes | ✓ | ✓ per page, volume or document | ✓ per volume, by `flow` and `@end` |
| **Other content** | | | |
| Tables | ~ [9] | ✓ by row or column, or as lists | ~ row by row [12] |
| Lists | ~ hanging indent | ✓ | ✓ list markers and counter styles |
| Mathematics | ✓ MathML, with liblouis math tables | ✓ MathML, through liblouisutdml or MathCAT | – (to be delegated to MathCAT) |
| Music | – | – | – (out of scope) |
| Images | ~ alt text | ~ alt text | ~ alt text, by `attr(alt)` |
| **Output** | | | |
| PEF | – [10] | ✓ | ✓ |
| BRF | ✓ | ✓ | ✓ |
| Braille encodings | ~ by the liblouis table list | ✓ many embosser and character set tables | ✓ any liblouis display table |
| Other formats | UTDML, XHTML for browsers | HTML preview, PDF, OBFL | Unicode braille text |
| **Back-translation** | ✓ to text or XHTML | – | – (out of scope) |

## Notes

1. louis-typeset reads any XML, but has base stylesheets only for DTBook and HTML; for
   other XML the user writes the whole stylesheet. It does not open an EPUB package,
   but reads the XHTML content documents in it one at a time.
2. liblouisutdml passes italic, bold and underline to liblouis as typeforms; nested
   emphasis is cut to the innermost level.
3. A hyphenation point is kept only where no translation rule spans it, so a broken
   word's braille is the same as the whole word's. This loses break points in contracted
   braille.
4. From the source's page break elements, with `string-set` and `string()`; page ranges
   and continuation letters are not implemented.
5. With `margin-bottom: 0` and `@bottom-right` the only
   bottom margin box, the body's last line shares its row with the box, as in the
   Pipeline, where it becomes OBFL `allow-text-flow`; the gap before the number is the
   content's leading blanks. A line that does not fit is broken again, shorter, as in
   Dotify and liblouisutdml. liblouisutdml shares the first and last line with
   `pageNumberTopSeparateLine no` and `pageNumberBottomSeparateLine no`, with two
   blanks before the number.
6. liblouisutdml's manual describes volume splitting and per-volume contents as still
   under development, and its `volumeSem` setting is not read by the code.
7. The Pipeline parses `min-length` in `@volume`, but its conversion to OBFL was not
   found to pass it on to Dotify.
8. louis-typeset makes the list's elements from the headings, as the Pipeline's
   `generate-toc.xsl` does, and lays it out with ordinary CSS: braille page numbers
   and leaders (`target-counter()`, `leader()`), per volume with
   `-louis-references`. A list the source already has is laid out the same way.
9. liblouisutdml can align columns; its manual suggests linearising rows instead.
10. liblouisutdml accepts `formatFor pef`, but its PEF writer produces no PEF.
11. `css/bana.css`; what it leaves out is listed in
    [Limitations.md](Limitations.md#bana).
12. By the base stylesheets, a row's cells one after the other; columns are not
    aligned.

## In short

- **liblouisutdml** has the widest range of content: mathematics, back-translation and
  many input formats through its semantic-action files. Its configuration is its own,
  volume splitting is unfinished, and it writes BRF rather than PEF.
- **The DAISY Pipeline with Dotify** has the most complete layout: tables, footnotes,
  generated contents lists, volume splitting by cost, many output formats, and support
  for formatting standards. It is a Java framework with a web service, configured with
  braille CSS.
- **louis-typeset** is a small command-line prototype on the same braille CSS model as
  the Pipeline, without the OBFL step. It reads DTBook and HTML, and covers pages,
  volumes with front and back matter, page references and generated contents lists;
  aligned tables, footnotes and per-language translation tables are not implemented yet.
  Mathematics is to be delegated to MathCAT; music and back-translation are out of
  scope.

## Sources

- liblouisutdml: `doc/liblouisutdml.texi`; `liblouisutdml/transcriber.c` (inline
  translation, emphasis), `transcribe_paragraph.c` (keeps), `makeContents.c`,
  `makeEndnotes.c`, `utd2pef.c`, `readconfig.c`; `lbu_files/` (semantic-action files).
- DAISY Pipeline: `modules/common-options.xpl`; `liblouis-utils`
  (`LiblouisTranslatorJnaImplProvider.java`); `dotify-utils` (`css-to-obfl.xsl`,
  `generate-obfl-layout-master.xsl`, `obfl-css-definition.xsl`); `dtbook-to-pef`
  (`_notes.scss`, `_tables.scss`, `_generate-toc.scss`); `pef-utils`; `modules/NEWS.md`;
  Dotify's `VolumeProvider.java`.
- louis-typeset: [README.md](../README.md), [Architecture.md](Architecture.md).
