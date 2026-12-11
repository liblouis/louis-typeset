# louis-typeset: MVP plan

Design: louis-rs `doc/adr/0017-braille-formatter.org` (PROPOSED), whose "As built"
section records the decisions made since. The MVP covered stages 1-6 without the
fixpoint; "After the MVP" below lists what was added since: page references,
volumes, front and back matter, among others.

## Goal

Format *Kleinere Novellen* into paged German contracted braille (`de-g2.ctb`) as
PEF, with contractions working across inline element boundaries.

Target document: `dtbook/kleinere_novellen/kleinere_novellen.xml` from
https://github.com/sbsdev/ebraille-sample-books (CC0 1.0, DTBook, `xml:lang="de"`).
It is plain prose: `level1`-`level3`, `h1`-`h3`, `p` (558), `em` (171, speaker names
and emphasis), `pagenum` (176, also inline within `p`), one `list` of `li`/`lic`
(the print table of contents), one `note`. The stylesheet hides `pagenum` and
`noteref`/`note` in the MVP.

The document has no emphasis inside a word, so cross-node contraction is tested
with fixtures, not with the book.

Second document, after the MVP: `dtbook/greatpainters/greatpainters.xml` from the
same repository (English, also published by DAISY). It adds `imggroup`, `caption`,
`byline`, `blockquote` and 10 notes. It typesets in `en-us-g2.ctb` with
`css/greatpainters.css` and no code changes: pictures as their `alt` text and
caption, notes as endnotes through `flow: notes` and `@volume { @end { ... } }`.
Open: note references are plain numbers in the text, and the table has no
definition for "Ī" (U+012A), which comes out as an escape.

## Input and output

    louis-typeset --table de-g2.ctb --css book.css in.xml > out.pef
    louis-typeset --table de-g2.ctb --css book.css --text in.xml   # pages as text, form feed between pages

Dependencies: `louis-rs` 0.4 (crates.io), `roxmltree`, `cssparser` and `selectors`
(`simplecss` until after the MVP).

## Stylesheet subset

- `display: block | inline | none`
- `margin-left`, `margin-right` (cells), `margin-top`, `margin-bottom` (lines)
- `text-indent` (cells)
- `text-align: left | center`
- `page-break-before: always`, `page-break-after: always`
- `text-transform: <class>...`: emphasis classes the table declares with
  `emphclass` (`em { text-transform: italic }`), used as written; a class the table
  does not declare gives a warning. Cumulative inheritance, as braille CSS
  specifies. No Pipeline `-louis-` prefix, no print hints such as `font-style`
- `@page { size: 40 25 }` and one margin box with `counter(page)`

## Milestones

|      | Step                                                                                                                                  | Done when                                            |
|------|---------------------------------------------------------------------------------------------------------------------------------------|------------------------------------------------------|
| M0 ✓ | Cargo project, CLI reading the three inputs                                                                                           | the parsed tree prints                               |
| M1 ✓ | Cascade: specificity, source order, inheritance of the few inherited properties                                                       | computed-style fixtures pass                         |
| M2 ✓ | Box tree: blocks with runs of inline segments, anonymous blocks for mixed content, XML whitespace collapsing                          | box-tree fixture matches                             |
| M3 ✓ | Translate: one `translate_with_options` per run, emphasis as `EmphasisSpan`s, split back per segment through `output_positions`       | `wo<em>rd</em>` contracts across the boundary        |
| M4 ✓ | Flow: greedy line breaking, margins, indent, centering; a word longer than the line is cut at the line width                          | line fixtures pass                                   |
| M5 ✓ | Paginate: fixed page height, forced breaks, page number in its margin box. simplecss skips at-rules, so `@page` needs its own parsing | page fixtures pass                                   |
| M6 ✓ | Serialize: PEF, and the `--text` dump the fixtures compare against                                                                    | the whole book formats and the PEF opens in a viewer |

Line breaks go where the input has whitespace, mapped through `output_positions`,
not at blank braille cells: a blank cell is not necessarily a word gap.

Fixtures: one directory per case with `input.xml`, `style.css`, `expected.txt`;
translation fixtures also have a small `table.utb` without includes, so they do not
depend on liblouis tables. A differing output goes to `actual.txt` next to
`expected.txt`; `BLESS=1 cargo test` writes it to `expected.txt` instead, to review
with `git diff`.

## Not in the MVP

| Left out                                | Add when                                                  |
|-----------------------------------------|-----------------------------------------------------------|
| tables                                  | the second document or a user needs them                  |
| a translation table per language        | it is settled how a table is chosen; see below            |

Size: about 2.5-3k lines of Rust.

## Out of scope

- A library API: louis-typeset is a command-line tool.
- Mathematics, chemistry and music. For mathematics, MathCAT (MathML to braille, in
  Rust) would be the way, if it is ever wanted.
- Back-translation: louis-typeset typesets braille, it does not read it back.

## After the MVP

- `cssparser` + `selectors` instead of `simplecss`: Selectors Level 4 and nested
  at-rules.
- `::before`/`::after` with `content: <string> | attr() | counter() | counters()...`,
  inline or as a block; `counter-reset`, `counter-increment`.
- `display: list-item` with the `list-item` counter and an inline `::marker`, by
  default from `list-style-type` (a counter style, a string or `none`). Counter styles:
  decimal, lower/upper alpha and latin, lower/upper roman. Not yet: symbolic styles
  (`disc` ...), `@counter-style`, the `list-style` shorthand.
- `hyphens: none | manual | auto`: soft hyphens, and the `hyphenation` crate's
  embedded TeX patterns by `xml:lang` (the tables' `.dic` files are partly tailored
  for `nocross` only). A point is kept only where no rule translates across it; the
  braille of the word is not retranslated around the break. Embedding all languages
  doubles the binary (about 3 MB more). Not yet: a language from the command line,
  breaking after an existing hyphen without adding one.
- Print page numbers and running headers with `string-set` (CSS GCPM): strings,
  `attr()`, counters and `content()`, also on elements with `display: none`; margin
  boxes with `content: <string> | counter(page) | string(name, first | start | last |
  first-except)`; `text-align: right`. Not yet: page ranges that collapse equal ends
  ("12" for "12-12"), separator lines with leaders, `string-set` values with commas
  inside strings.
- Keeps: `page-break-before/after: avoid`, `page-break-inside: avoid`, `orphans` and
  `widows` (2 by default, inherited). A full page ends at its last line a page may end
  after, or full if there is none; a forced break wins over a keep.
- Page references: `target-counter(attr(href) | "#id", page[, style])` and
  `leader("cells")` in `content`, the leader's cells as written (braille). The book is
  laid out again until every reference's page is the page it was laid out with, at
  most 5 times, else a warning; usually twice, which doubles the time. A missing
  target warns and gives no number.
- Double-sided pages: `--duplex` makes odd pages right pages and even ones left
  pages, and sets `duplex` in the PEF. `@page :left` and `@page :right` take margin
  boxes, `content: none` removes one. `page-break-before`/`-after: left | right` start
  a blank page first if need be; a blank page is numbered but has no margin boxes.
  Single-sided, every page is a right page.
- Volumes: `@volume { max-length; min-length }` in pages. The fewest volumes of at
  most `max-length` pages, at least `min-length` each if possible; of those, the
  split that starts the fewest volumes after no forced page break (mid-chapter),
  then the most even. Double-sided, a volume starts on a right page. Page numbers run
  through the book. Each volume is a PEF `<volume>`; `--text` separates volumes by
  two form feeds.
- Front and back matter: `flow: <name>` takes elements out of the book into a named
  flow; `@volume { @begin { content: flow(name); page: <name> } }` lays the flows out
  at the start of each volume, `@end` at its end, on pages of their own named by
  `page` (`@page front`). `counter(volume)` and `counter(volumes)` there;
  `-louis-references: volume` leaves out the child blocks that refer to no page of
  the volume. Their pages are numbered from 1 in each volume, each area by itself,
  and do not count for `max-length`, so they do not move the book's pages and need no
  fixpoint. `@volume:first` overrides lengths and areas for the first volume; margin
  boxes take `counter(volume)` and `counter(volumes)`.
- BRF: `--brf` writes the pages with CR LF line ends, a form feed after each page,
  all volumes in one file; double-sided, a volume of an odd number of pages is
  padded with a blank page. `--braille-encoding` names the display table,
  `en-us-brf.dis` by default. Layout works on Unicode braille, so the encoding is
  applied to the finished pages with louis-rs's `Encoder`, not during translation.
  Not yet: a file per volume.
- Computer braille: `text-transform: computer_braille`, with the main table's `comp6`
  rules between `begcomp` and `endcomp`; no table change. It needs louis-rs 1935b53
  and 64e950f: the louis-rs dependency is a path until a release has them, and
  louis-typeset can be published only after that.
- Not yet: a translation table per language. Prior art: DAISY Pipeline picks the
  main table with a liblouis metadata query and switches only by CSS
  (`@text-transform name { locale: en }`, the main query with that feature
  replaced), not by `xml:lang`; the SBS module keeps foreign passages in the German
  tables, uncontracted; liblouisutdml changes tables by file name (`changetable`).
  Open: whether `xml:lang` picks a table, by which query, and the contraction of
  foreign passages. Translating each stretch of a run with its own table is drafted
  in a stash.
