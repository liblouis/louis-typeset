# Limitations

What louis-typeset does not do yet, what it leaves out on purpose, and the questions
still open. What it does is in the [README](../README.md); how, in
[Architecture.md](Architecture.md).

## Left out for now

| Left out                          | Add when                                          |
|-----------------------------------|---------------------------------------------------|
| tables with aligned columns       | ADR-0005 is taken up again; see below             |
| a translation table per language  | it is settled how a table is chosen; see below    |
| a library API                     | another program needs to typeset in-process       |
| footnotes at the foot of the page | a braille code or a user asks for them; see below |

## Tables

The base stylesheets lay a table out row by row, its cells separated by "; ", as
liblouisutdml's manual suggests. Not yet:

- `colspan` and `rowspan` are not read, so the cells after a spanning one seem to be
  in the wrong column. SBS's
  [dtbook2sbsform](https://github.com/sbsdev/dtbook2sbsform) repeats the spanning
  cell's text in every place it covers when row by row, and leaves the other places
  empty when aligned.
- A cell's column heading is not repeated with it.
- `table-footer-group` places the foot after the body once; it does not repeat it on
  every page, as CSS allows, nor is the head repeated.
- Aligned columns. dtbook2sbsform makes each column as wide as its widest cell, two
  blank cells between them, underlines the heading row and fills up short cells with
  guide dots, and also gives the table with rows and columns exchanged. It does not
  wrap cells. [ADR-0005](adr/0005-tables-in-aligned-columns.org) decides for
  columns where they fit and rows otherwise. It was put on hold because the
  [Braille CSS](https://braillespecs.github.io/braille-css/20210129/) draft has no
  tables; under [ADR-0007](adr/0007-follow-w3c-css-and-braille-css-for-braille.org)
  the table values of `display` are W3C CSS's, so that reason no longer holds and
  ADR-0005 can be taken up again.

## CSS

louis-typeset follows W3C CSS where it defines a feature, and the
[Braille CSS](https://braillespecs.github.io/braille-css/20210129/) draft of 29
January 2021 for what is braille's own: volumes, named flows, translation through
`text-transform`, braille strings and borders of a braille cell
([ADR-0007](adr/0007-follow-w3c-css-and-braille-css-for-braille.org)).

Not supported yet, of W3C CSS:

- **Text:** `white-space: break-spaces`; `word-spacing` and `letter-spacing`;
  `hyphenate-character` on inline elements (the block's applies); `line-height`
  other than whole lines (a braille page has no half lines); `text-transform`'s
  own keywords (`uppercase`, `capitalize` ...).
- **Lengths:** units (`ch`, `lh`, `mm` ...); lengths are numbers of cells and lines.
- **Counters:** `@counter-style`.
- **Pages:** declarations other than margin boxes in `@page :left`, `:right`, `:first` and
  `:blank`; the margin boxes on the left and right and in the corners; page groups
  (`:nth()`); running elements; footnotes.
- **Media:** the size features (`width`, `height`, `aspect-ratio`, `orientation`,
  with `min-`/`max-` and the range syntax, such as `(width >= 40)`, in cells as
  other lengths are), which wait for where the width comes from without pages
  (#3). The other media features (colour, pointer, user preferences ...) have no
  braille meaning, so they are left out; a query with one is dropped with a
  warning.
- **Boxes:** `padding-top` at the top of a page that does not follow a forced page
  break is dropped, as a margin is, unless a `border-top` comes before it.

Not supported yet, of the draft:

- **Boxes:** `border-left` and `border-right` (so the `border` shorthand only with
  them `none`); `left` and `right`, whose meaning in the draft is its own and is
  left undefined there.
- **Pages:** `size: auto`, `:top-of-page`, and `string()`'s `spread-` keywords.
- **Volumes:** the `volume` property and the volume type selectors it names. A
  volume breaks only between pages, so a `prefer` that does not fall at the start of
  a page has no effect.
- **Flows:** `::alternate` and `::duplicate`. `flow(name)` without a second argument
  holds all the flow's elements, as `document`: the draft's default is not settled,
  the text about it (`backward`, `forward`) is commented out.

Where louis-typeset departs from W3C CSS, on purpose:

- Lengths are numbers of cells and lines, without a unit (`margin-left: 2`,
  `size: 40 25`), as in the draft and the DAISY Pipeline.
- `text-transform` takes names of translation modes, as the draft has it, where W3C
  CSS has a fixed list of keywords; `border-top` and `border-bottom` take a braille
  cell, as the draft has it, where W3C CSS has a width, style and colour.
- Tables are laid out row by row, with W3C CSS's table values of `display`; see
  [Tables](#tables).

`list-style-type` takes any string and translates it, as text in CSS is, where the
draft allows a braille string only. A braille string still comes out as it is, but
text lets one stylesheet serve several braille codes: `css/bana.css`'s `"• "` is
`⠸⠲` in UEB and whatever another table makes of a bullet.

## Out of scope

- Translating mathematics: that should be delegated to
  [MathCAT](https://github.com/daisy/MathCAT) (MathML to braille, in Rust), which is
  not done yet.
- Chemistry and music.
- Back-translation: louis-typeset typesets braille, it does not read it back.

## Not yet

- **Generated contents lists:** the list always goes first in the root element, to
  be placed by `flow`; the DAISY Pipeline's way of asking for one (`@-daisy-xslt`
  with `generate-toc.xsl`, `-obfl-toc-range`) is not read, so a Pipeline stylesheet
  needs its at-rule changed. Removing `id`s from the copied heading content also
  removes `xml:id`.
- **HTML input:** the HTML parser's errors are not reported, as browsers do not;
  a broken document can come out as odd braille rather than an error. The XHTML
  namespace of HTML elements is put in after parsing, as xmloxide leaves it out
  ([xmloxide#92](https://github.com/jonwiggins/xmloxide/issues/92)).
  `lang=""`, which pandoc writes for a document without a language, gives a
  hyphenation warning naming no language.
- **Counter styles:** `@counter-style`, and the predefined styles other than those
  listed in the README (`disclosure-open`, `lower-greek` ...); the `list-style`
  shorthand. `css/html.css` does not read `ol`'s `start` and
  `reversed` or `li`'s `value`, nor `css/dtbook.css` `list`'s `start`:
  `counter-reset` and `counter-set` take no `attr()`.
- **`@import`:** `layer()` and `supports()` on it; `@layer`.
- **Hyphenation:** a language from the command line; breaking after an existing
  hyphen without adding one. Embedding the patterns of all languages makes the binary
  about 3 MB larger.
- **Cutting a word:** a word longer than the line is cut where a character's braille
  starts, but in braille that is ready-made (`text-transform: none`) every cell is a
  character of its own, so the cut can fall inside a symbol of several cells, such
  as Nemeth's multiplication cross; a zero width space (U+200B) in the input marks
  where a line may break instead. No indicator marks a cut; whether one should is
  for the braille code.
- **Named strings and margin boxes:** page ranges that collapse equal ends ("12" for
  "12-12"), separator lines with leaders, `string-set` values with commas inside
  strings.
- **A shared last line:** only the bottom one, with `@bottom-right`; BANA also lets
  text share line 1 with the print page number. The box is measured with the page's
  lines as first cut, so a `string()` in it with the `last` policy can change when a
  line moves to the next page.
- **Borders:** only `border-top` and `border-bottom` with one cell, as wide as the
  block. Not `border-left`, `border-right`, the `border-*-pattern`, `-width`,
  `-style` and `-align` longhands, an underline under each line of a block rather
  than once under all of them, or a box closed at the end of a page and opened again
  on the next, as BANA asks.
- **BRF:** a file per volume.
- **Notes:** a note placed after the paragraph or block that refers to it, for
  example by a flow that is emptied at the end of the enclosing block. Notes at the
  end of a volume work now, by `flow` and `@end`.
- **Page references:** the layout usually runs twice, which doubles the time.

## Footnotes at the foot of the page

Braille codes usually place a note after the paragraph that refers to it, or at the
end of the chapter or volume, rather than at the foot of the page: a braille page is
short and does not match a print page. Notes at the foot of the page would need an
area that takes lines from the page body and interacts with keeps, widows and volume
splitting, so they are left out; notes after the paragraph are the planned
alternative.

## BANA

`css/bana.css` follows BANA's *Braille Formats 2016* where louis-typeset can; the
numbers are the manual's rules. Not yet:

- The print page number shares line 1 with the text or running head (1.11.2): the
  text starts on line 2.
- Continuation pages repeat the print page number with a letter, `a7`, `b7`
  (1.11.7), and a page change inside a braille page is a line of dots 36 ending in
  the new number (1.11.3), unless it falls at the top of the page.
- Runovers of a nested list are two cells right of its deepest level, `1-5, 3-5`
  (8.5.1); they are two cells right of their own item's.
- A list does not begin on the last line, and its first item on the next-to-last
  only if it fits on it (8.3.5); a heading before a list keeps the first line of
  its first item with it, not the whole item (8.3.5d).
- Running heads (1.8), page number prefixes (`p` for front matter, `t` for
  transcriber's pages), the contents (2.10), transcriber's notes (3), boxes
  and tables (11). Tables come out as in the base stylesheets, all row by row; BANA has
  that for wide tables only (11.17), with a colon after the first column, three dots 5
  for an empty cell and a transcriber's note.

## The sample books

*Great Pictures* (`css/greatpainters.css`): note references are plain numbers in the
text, and `en-us-g2.ctb` has no definition for "Ī" (U+012A), which comes out as an
escape.

## Open: a translation table per language

Whether `xml:lang` picks a table, by which query, and how foreign passages are
contracted. Prior art:

- The DAISY Pipeline picks the main table with a liblouis metadata query and switches
  only by CSS (`@text-transform name { locale: en }`, the main query with that feature
  replaced), not by `xml:lang`.
- The SBS module keeps foreign passages in the German tables, uncontracted.
- liblouisutdml changes tables by file name (`changetable`).

A draft that translates each stretch of a run with its own table exists, but is not
published.
