# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/)
and this project adheres to [Semantic Versioning](https://semver.org/).

<!-- next-header -->

## [Unreleased] - ReleaseDate

### Added
- `cargo bench --bench typeset` times whole runs of the program on generated books.

### Fixed
- `--coverage` no longer counts, for a rule with no declarations such as `span {}`,
  the elements that another rule gives a declaration, such as `[style="italic"]`
  (#12).

## [0.3.0] - 2026-12-23

### Changed
- A run is translated in one call across its forced line breaks, so that an
  emphasized listing is one passage, with its indicators before its first line and
  after its last rather than around each line (#6); it is split only at a forced
  line break that a translation rule would span, so contractions still do not.
- louis-typeset follows W3C CSS where it defines a feature, and the Braille CSS
  draft for what is braille's own (ADR-0007, replacing ADR-0006), as the draft's
  author now does in the DAISY Pipeline, so standard features the draft left out,
  such as `string(name, first-except)` and `white-space: pre`, are supported.
- The media types `braille` and `embossed` match nothing, as Media Queries 4 says,
  with a warning naming the media features to use instead:
  `@media (grid) and (overflow-block: paged)` for what was `@media embossed`.
- `counter-set` is applied after `counter-increment`, a list item's implicit one
  included, as CSS Lists orders them, where it came before, as the Braille CSS
  draft orders them: `counter-set: list-item 4` now numbers a list item 4, not 5.

### Added
- The liblouis tables (3.40.0) are built in, from louis-rs 0.4.4. They are used if
  `LOUIS_TABLE_PATH` is not set, after the current directory, so louis-typeset works
  right after `cargo install louis-typeset`.
- `doc/Cookbook.md`: common braille layouts and the CSS for each.
- `--layout continuous`, for a braille display or notetaker: one continuous stream
  of lines of `--cells-per-line` cells (40 by default), without pages or volumes, as
  BRF or Unicode braille with no form feeds. Media queries see
  `overflow-block: scroll`, so one stylesheet can hold the rules of both layouts;
  `@page`, page breaks and volume breaks have no effect, and a page reference is left
  out, with a warning (#3).
- `--coverage` also lists the rules with no declarations that match elements, such
  as a placeholder `a {}`, whose elements count as matched although the rule gives
  them nothing.
- The counter styles `disc`, `circle` and `square`, whose marker is the symbol and a
  space.
- `break-before`, `break-after` and `break-inside`, as CSS Fragmentation has them, the
  standard names for the `page-break-*` properties, which stay as legacy aliases.
- The media features `grid`, `overflow-block` and `update` in `@media` and after
  `@import`, with `and`, `or`, `not` and parentheses, as Media Queries 4 has them:
  the output is a grid, `paged`, and does not `update`.
- `white-space: pre` and `nowrap`, as CSS Text has them: a line breaks only at a
  newline, or not at all, and a line too long for the page is cut at its edge.
- `text-indent` with `each-line` and `hanging`, as CSS Text has them: with
  `each-line` a line after a forced line break is indented too, so a listing's
  runovers can be set apart (#6); with `hanging` the other lines are.
- `string(name, first-except)` again, as CSS GCPM has it: nothing on the page that
  sets the string, so a running head is left off the page of its heading.

### Fixed
- A word longer than the line with no break point is cut where the braille of a
  character starts, so the cells of one character stay together, and each such cut
  gives a warning with its volume, page and line (#5).

## [0.2.0] - 2026-12-18

### Added
- `padding-top`, `padding-bottom`, `padding-left`, `padding-right` and the `padding`
  shorthand.
- `--coverage`: lists the elements no rule of the stylesheet matches, the
  selectors that match no element, and the declarations that have no effect, such
  as a margin on an inline element (#12).
- A line may break at a zero width space (U+200B), which gives no blank cell
  any more, as Braille CSS has it (#4).
- `volume-break-before`, `volume-break-after` and `volume-break-inside`: forced,
  preferred and avoided volume breaks.
- `@volume:last` and `@volume:nth(<n>)`: lengths and `@begin`/`@end` for the last
  and the nth volume, over `@volume`.
- `flow()`'s second argument in `@begin` and `@end`: `flow(name, volume)` holds the
  elements of the flow that would be in the volume, such as its notes;
  `flow(name, document)` all of them, as `flow(name)` does.
- `white-space: pre-wrap`: spaces and tabs are kept, a newline is a forced line break,
  and lines wrap after the last space of a sequence.
- The `line-height` property, in whole lines: blank lines after each line of a block.
- `text-transform: none`: text that is braille already is kept as it is, not
  translated. As Braille CSS has it, `auto` under it translates again.
- The `hyphenate-character` property: the cell that ends a hyphenated line, `auto`
  for the translation of a hyphen as before.
- The `page` property: a block goes on pages of the named page, with that page's size,
  margins and margin boxes, starting a page where the page changes.
- `@page :blank`: margin boxes for a page left blank by a page break to a side, or
  after an odd number of front matter pages, double-sided.
- `@page :first`: margin boxes for the first page of each volume, the first of its
  front matter if it has any, over those of `:left` and `:right`.
- The `border` shorthand, with its left and right `none`, as left and right borders
  are not drawn: `border: ⠒ none`.
- `target-text()` and `target-string()` in `content`: the text of the element a URL
  points to, and the named string in effect there. A reference to an id no element
  has is reported as `reference: no element with id ...` instead of
  `target-counter: ...`.
- The `margin` shorthand, with one to four values.
- `counter-set`, applied after `counter-reset` and before `counter-increment`, as
  Braille CSS orders them.
- `@media`: the rules for `embossed` or `all` apply and those for other media do
  not, as Braille CSS says, also for a media list after `@import`.
- `string()` takes Braille CSS's `start-except-last` and `last-except-start`, for a
  range of print pages, and the `page-` form of each keyword.
- `css/html.css` and `css/dtbook.css` lay tables out row by row: each row starts a
  line, its cells separated by "; ", and stays on one page; a caption and the table's
  head stay on the page of what follows, and the foot comes last.
- `display: table-footer-group` lays an element out after its siblings, for DTBook's
  `tfoot`, which comes before the body in the source.
- `css/dtbook.css` numbers list items as `css/html.css` does: `list type="ol"` in the
  style of its `enum`, no marker for `ul` and `pl`, items hanging by two cells.
- `css/bana.css`, BANA's *Braille Formats 2016* on top of `css/html.css` or
  `css/dtbook.css`: page numbers, 3-1 paragraphs without word division, centered,
  cell-5 and cell-7 headings, lists in 1-3 margins with bullets.
- `css/html.css` numbers list items: `ol` from 1, a nested one too, in the style of
  its `type`; `ul` and `menu` items have no marker; items hang by two cells, and an
  item's first paragraph follows its number.
- `white-space: pre-line` makes a newline a forced line break; `css/html.css` and
  `css/dtbook.css` break the line at `br` with `br::before { content: "\A";
  white-space: pre-line }`, and `css/html.css` keeps the lines of `pre`.
- The input can be standard input, given as `-` or left out; it is read as XML
  unless `-I html` says otherwise.
- `css/verwandlung.css`, a third sample: Kafka's *Die Verwandlung* from Project
  Gutenberg's HTML5 edition, with `css/html.css` and a generated contents list.
- `border-top` and `border-bottom` with one braille cell draw a line of it above or
  below a block, for underlined headings and box lines; the line stays on the page
  of its block.
- `-louis-underline` with one braille cell draws a line of it under a block's text,
  only as wide as the text, as the DAISY Pipeline's `-obfl-underline` does.
- `@import` takes in another stylesheet, so a sheet can be put together from parts,
  such as one for the document type and one for a braille authority's rules.
- With `margin-bottom: 0` and `@bottom-right` the only bottom margin box, the
  body's last line shares its row with the box, as BANA places the braille page
  number; a line that does not fit beside it is broken again, shorter.
- `@-louis-contents <id> { headings: h1, h2 }` generates a contents list from the
  headings, as the DAISY Pipeline does: a nested list of links with a copy of each
  heading, first in the root element, styled, placed and filtered per volume with
  ordinary CSS (ADR-0002).
- `@namespace` declares a default namespace and prefixes for selectors, such as
  `[epub|type~=pagebreak]`, each for its own sheet, as CSS Namespaces specifies.
- HTML input: a `.html` or `.htm` file, or any with `-I`/`--input-format html`, is
  parsed as the HTML standard says, HTML elements in the XHTML namespace;
  `:lang()` and hyphenation read HTML's `lang` as well as `xml:lang` (ADR-0004).
- `css/html.css`, a base stylesheet for HTML and XHTML, as `css/dtbook.css` is for
  DTBook, with print page numbers from EPUB's page breaks.
- `-o`/`--output` writes to a file instead of standard output; without
  `--output-format`, its extension (`.pef`, `.brf`) gives the format.

### Changed
- The default output is Unicode braille instead of PEF: `louis-typeset …
  > book.pef` now writes Unicode braille, so use `-o book.pef` or `-O pef`.
- One output format option, `-O`/`--output-format pef|brf|unicode`, replaces
  `--text` and `--brf`.
- `string(name, first-except)`, CSS GCPM's keyword, is no longer accepted, as
  Braille CSS does not have it; its `start-except-last` and `last-except-start` are
  for ranges of print pages. A running head that `first-except` left off the page
  whose heading sets it cannot be written with Braille CSS's keywords: the
  declaration is dropped with a warning, and the margin box shows nothing.
- A blank page has the margin boxes of its side, as Braille CSS says, unless
  `@page :blank` gives others; it had none. `css/html.css`, `css/dtbook.css` and
  `css/bana.css` clear theirs with `@page :blank`, so books typeset with them come
  out the same.
- `css/greatpainters.css` ends each volume with the notes of that volume only, with
  `flow(notes, volume)`.
- A braille space (U+2800) in the text is white space, as Braille CSS says: it
  collapses with the other white space, and a line may break there.
- `css/html.css` sets `pre` to `white-space: pre-wrap`, so its indentation is kept.
- The input is parsed with xmloxide instead of roxmltree, as a step towards
  reading HTML5 (ADR-0004) and generating contents lists (ADR-0002). Books come
  out the same; a parse error is worded differently, still with line and column.

### Fixed
- A warning about a declaration in an imported stylesheet names that stylesheet,
  not the one given with `--css`.

## [0.1.0] - 2026-12-11

### Added
- First release: lays out XML documents into paged braille according to a
  braille CSS stylesheet, with louis-rs for translation, as PEF, BRF or
  Unicode braille text. Contractions work across inline element
  boundaries. It supports generated content and counters, hyphenation,
  emphasis and computer braille, print page numbers and running headers,
  keeps, page references with leaders, double-sided pages, and volumes
  with front and back matter; the README lists the CSS it takes.

<!-- next-url -->
[Unreleased]: https://github.com/liblouis/louis-typeset/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/liblouis/louis-typeset/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/liblouis/louis-typeset/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/liblouis/louis-typeset/compare/0c2b693...v0.1.0
