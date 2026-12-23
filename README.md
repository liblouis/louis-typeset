# louis-typeset

Lays out XML and HTML documents into paged braille according to a CSS stylesheet
(see [Supported CSS](#supported-css)), using
[louis-rs](https://github.com/liblouis/louis-rs) for translation. The output is
[PEF](https://braillespecs.github.io/pef/pef-specification.html), BRF, or the pages
as lines of Unicode braille.

It is meant as a replacement for
[liblouisutdml](https://github.com/liblouis/liblouisutdml), configured with CSS, as
the [DAISY Pipeline](https://daisy.github.io/pipeline/) is, instead of
semantic-action files. Contractions work across inline
element boundaries (`wo<em>rd</em>`): each block's text is translated in one call.

Status: an early prototype, so its options and the CSS it takes may still change.
It typesets three sample books: a German DTBook novel in contracted braille
(`de-g2.ctb`), in volumes with a contents list per volume, an English one
(`en-us-g2.ctb`) with pictures and endnotes, and a German HTML5 novella from
Project Gutenberg with a generated contents list. The design and its reasoning are in
louis-rs's
[ADR-0017](https://github.com/liblouis/louis-rs/blob/main/doc/adr/0017-braille-formatter.org);
[doc/Limitations.md](https://github.com/liblouis/louis-typeset/blob/main/doc/Limitations.md) lists what is not done yet.
[doc/Architecture.md](https://github.com/liblouis/louis-typeset/blob/main/doc/Architecture.md) describes how it works, and
[doc/Comparison.md](https://github.com/liblouis/louis-typeset/blob/main/doc/Comparison.md) compares it with liblouisutdml and the DAISY
Pipeline.

## Installation

    cargo install louis-typeset

The liblouis translation tables are built in. A table in the current directory comes
before the built-in one of the same name. To use other tables, such as those of a
[liblouis](https://github.com/liblouis/liblouis) checkout, list their directories in
`LOUIS_TABLE_PATH`; the built-in tables are then not used:

    export LOUIS_TABLE_PATH=~/src/liblouis/tables

## Usage

    louis-typeset --table de-g2.ctb --css css/book.css -o book.pef book.xml
    louis-typeset --table de-g2.ctb --css css/book.css book.xml | less

Any HTML can be typeset with `css/html.css` alone, which makes the usual elements
blocks and hides the head; a stylesheet of your own that imports it can do more.
Other formats can go through pandoc first:

    louis-typeset --table en-ueb-g2.ctb --css css/html.css -o page.pef page.html
    pandoc -s -t html5 notes.md | louis-typeset --table en-ueb-g2.ctb --css css/html.css -I html

The input is a file, or standard input if it is `-` or left out.

- `--table`: translation tables, comma separated, looked up as
  [above](#installation)
- `--css`: the stylesheet
- `-I`, `--input-format`: how to read the input; by default `html` for a `.html` or
  `.htm` file, else `xml`, standard input included:
  - `xml`: XML, XHTML and EPUB content documents included, parsed strictly
  - `html`: HTML, parsed as browsers do: missing tags are added and malformed
    markup is repaired without a warning. HTML elements are in the XHTML
    namespace, and `epub:type` is a plain attribute of that name
- `-o`, `--output`: the file to write, instead of standard output
- `-O`, `--output-format`: the output format; by default the extension of `--output`
  says which (`.pef`, `.brf`), else Unicode braille:
  - `pef`: PEF
  - `brf`: BRF, with CR LF line ends and a form feed after each page, all volumes in
    one file; double-sided, a volume with an odd number of pages gets a blank page
  - `unicode`: Unicode braille, a form feed between pages and two between volumes
- `--braille-encoding`: for BRF, a liblouis display table (`.dis`) saying which
  characters stand for the cells, `en-us-brf.dis` (braille ASCII) by default; a
  cell it has no character for stays Unicode braille, with a warning
- `--duplex`: double-sided; odd pages are right pages
- `--layout`: how the braille is laid out:
  - `paged` (the default): on pages, as `@page` says, split into volumes as
    `@volume` says
  - `continuous`: one continuous stream of lines, without pages or volumes, for a
    braille display or notetaker. `@page`, page breaks and volume breaks have no
    effect, as CSS has it for continuous media; `@volume`'s `@begin` and `@end`
    come before and after the body, once; `target-counter(…, page)` is left out,
    with a warning. The output is BRF or Unicode braille with no form feeds; PEF has
    pages, so it cannot be continuous
- `--cells-per-line`: for `--layout continuous`, the cells per line, as many as the
  display has, 40 by default; paged, the width comes from `@page`
- `--coverage`: list on standard error, to see what a stylesheet does not cover yet
  and which of its selectors are mistaken:
  - by name and with their number, the elements that no rule of the stylesheet
    matches, leaving out those inside an element with `display: none`; with an
    empty stylesheet, every element. Such an element still inherits from its parent
  - the selectors that match no element, with the stylesheet they are in, as
    warnings name it, imported ones included
  - the rules with no declarations, none written or every one dropped, that match
    elements no other rule gives a declaration, with the number of those elements:
    they count as matched, although they get nothing, so a placeholder such as
    `a {}` shows here
  - the declarations that have no effect on the elements their rule matches, with
    their number: margins, borders, `-louis-underline`, `break-*`, `page-break-*` and
    `volume-break-*` on an inline element or pseudo-element, and `content` on an
    element. Inherited properties such as `text-align` are left out, as an inline
    element passes them on to the blocks inside it

With `louis-typeset` on the `PATH`, louis-rs's `louis` binary runs it as
`louis typeset`, as git runs `git-<name>` as `git <name>`.

Warnings, for example about unsupported CSS, go to standard error.

The `css/` directory has two base stylesheets to import, which say which elements
are blocks, what is hidden and where the print page number comes from:
[css/dtbook.css](https://github.com/liblouis/louis-typeset/blob/main/css/dtbook.css)
for DTBook, and
[css/html.css](https://github.com/liblouis/louis-typeset/blob/main/css/html.css)
for HTML, read as HTML or as XHTML.
[css/bana.css](https://github.com/liblouis/louis-typeset/blob/main/css/bana.css)
goes on top of either: the page, headings, paragraphs and lists of BANA's
*Braille Formats 2016*, as far as louis-typeset can lay them out. A book's
stylesheet imports a base sheet, then a formatting standard's, then has its own
rules:

    @import "html.css";
    @import "bana.css";

It also has the stylesheets of three sample books. Two are from
[ebraille-sample-books](https://github.com/sbsdev/ebraille-sample-books) and import
`css/dtbook.css`:
[css/book.css](https://github.com/liblouis/louis-typeset/blob/main/css/book.css) for
*Kleinere Novellen* and
[css/greatpainters.css](https://github.com/liblouis/louis-typeset/blob/main/css/greatpainters.css)
for *Great Pictures*. The third,
[css/verwandlung.css](https://github.com/liblouis/louis-typeset/blob/main/css/verwandlung.css),
imports `css/html.css` and is for Kafka's *Die Verwandlung* in
[Project Gutenberg's HTML5 edition](https://www.gutenberg.org/ebooks/22367), which
is not well-formed XML; the stylesheet's first lines say how to fetch and typeset it.

## Supported CSS

For common braille layouts and the CSS for each, see the
[cookbook](https://github.com/liblouis/louis-typeset/blob/main/doc/Cookbook.md); this
section lists everything that is supported.

louis-typeset follows W3C CSS where it defines a feature, and the
[Braille CSS](https://braillespecs.github.io/braille-css/20210129/) draft for what is
braille's own: volumes, named flows, translation through `text-transform` (so
`text-transform: italic` names an emphasis class of the translation table rather than
a font), braille strings and borders of a braille cell
([ADR-0007](doc/adr/0007-follow-w3c-css-and-braille-css-for-braille.org)).
Properties and at-rules starting with `-louis-` are its own extensions. A
declaration it does not support is dropped with a warning; what is left out, and
where louis-typeset departs from W3C CSS, is in
[doc/Limitations.md](doc/Limitations.md).

Lengths are numbers of cells and lines, without a unit. Selectors are those of
Selectors Level 4 that need no document state.

- **Stylesheets:** `@import "file.css"` or `@import url(file.css)`, before all other
  rules, takes in the rules of another sheet, found relative to the importing one;
  the importing sheet's own rules come after them and so win at equal specificity.
  `layer()` and `supports()` on `@import` are not supported
- **Media:** as Media Queries 4 has it, for `@media` and a media list after
  `@import`: of the media types only `all` matches, and `braille` and `embossed`
  are deprecated, match nothing and are reported. The output has the media features
  `grid`, `overflow-block` and `update: none`: `overflow-block` is `paged` with
  `--layout paged` and `scroll` with `--layout continuous`, so one stylesheet holds
  the rules of each in `@media (overflow-block: paged)` and
  `@media (overflow-block: scroll)`.
  A query is a media type, with `only` or `not` before it and conditions after
  `and`, or conditions alone: features in parentheses joined by `and` or by `or`,
  `not` before one. A query with another feature, such as `(width: 40)`, is
  dropped with a warning
- **Namespaces:** `@namespace epub url(http://www.idpf.org/2007/ops)` declares a
  prefix for selectors such as `[epub|type~=pagebreak]` or `epub|switch`, and
  `@namespace url(...)` a default namespace for type selectors; `|p` selects in no
  namespace, `*|p` in any. Without a default namespace a type selector matches in
  any namespace. As in CSS, a declaration holds for its own sheet only, after
  `@import` and before all other rules
- **Boxes:** `display` (`block`, `inline`, `list-item`, `none`, and
  `table-footer-group`: a block after its siblings, for `tfoot`), `margin-*` and
  the `margin` shorthand, `padding-*` and the `padding` shorthand (blank lines and
  cells between the borders and the content, which do not collapse with margins),
  `text-indent` (with `each-line`, each line after a forced line break too, and
  `hanging`, the other lines instead), `text-align` (`left`, `center`, `right`),
  `line-height` in whole
  lines (blank lines after each line of the block), `border-top` and
  `border-bottom` (`none` or one braille cell, such as `border-bottom: ⠒`: a line of
  it between the block's margins, kept on the page of the block), and the `border`
  shorthand with its left and right `none`, such as `border: ⠒ none`,
  `-louis-underline` (`none` or one cell: a line of it under the block's text, from
  its leftmost cell to its rightmost)
- **Forced line breaks:** `white-space: pre-line` makes a newline a line break, so
  `br::before { content: "\A"; white-space: pre-line }` breaks the line at `br`, as
  `css/html.css` and `css/dtbook.css` do; contractions do not span it, but emphasis
  does: an emphasized listing is one passage, with its indicators once.
  `white-space: pre-wrap` also keeps every space and tab, as `css/html.css` does for
  `pre`; lines wrap after the last space of a sequence, and spaces hang at a line's
  end. `white-space: pre` keeps them too, but a line breaks only at a newline, and
  `nowrap` collapses them as `normal` does, but a line does not break at all: a
  line too long for the page is then cut at its edge, as a word too long is. For a
  listing, `margin-left: 2; text-indent: -2 each-line` starts each line in cell 1
  and its runovers in cell 3
- **Generated content:** `::before`, `::after`, `::marker` with `content`: strings,
  `attr()`, `counter()`, `counters()`, `target-counter(attr(href), page)`,
  `target-text(attr(href))` (the text of the element it points to),
  `target-string(attr(href), name)` (the named string in effect there),
  `leader("⠄")`; `counter-reset`, `counter-increment`, `counter-set` (applied in
  that order, as CSS Lists has it, so `counter-set: list-item 4` numbers an item 4),
  `list-style-type` (a string, `none`, or a counter style: `decimal`,
  `lower-alpha`/`lower-latin`, `upper-alpha`/`upper-latin`, `lower-roman`,
  `upper-roman`, and the symbols `disc`, `circle` and `square`)
- **Translation:** `text-transform` names emphasis classes of the table, such as
  `italic`; `computer_braille` puts text in computer braille with the table's own
  rules; `none` keeps text that is braille already as it is
- **Hyphenation:** `hyphens` (`none`, `manual`, `auto`), by `xml:lang`, with
  embedded TeX patterns; `hyphenate-character` (a cell, or `auto` for the
  translation of a hyphen)
- **Line breaks:** a line may break at a zero width space (U+200B), which has no
  cell, unless a translation rule spans it. A word longer than the line with no
  break or hyphenation point is cut where the braille of a character starts, never
  inside it unless one character's braille is longer than the line, with a warning
  naming the volume, page and line
- **Pages:** `@page` with `size`, `margin-top`, `margin-bottom` and the margin boxes
  `@top-*` and `@bottom-*`; their `content` takes `counter(page)`,
  `counter(volume)`, `counter(volumes)` and `string()`; `@page :left`, `:right`,
  `:first` (the first page of a volume: of its front matter if it has any), `:blank`
  (a page left blank by a break to a side, or after odd front matter, double-sided)
  and named pages, which take margin boxes only. A blank page has the margin boxes of
  its side unless `:blank` gives others; `css/html.css`, `css/dtbook.css` and
  `css/bana.css` leave it without any. With `margin-bottom: 0` and `@bottom-right` the only bottom box, as
  in the DAISY Pipeline, the body's last line shares its row with the box, for
  BANA's page number: `@bottom-right { content: "   " counter(page) }`, the gap
  being the content's leading blanks. A line that does not fit beside the box is
  broken again, shorter
- **Breaks:** `break-before` and `break-after` (`page`, `always`, `all`, `avoid`,
  `avoid-page`, `left`, `right`, `recto`, `verso`; the column and region values do
  nothing, as there are neither), `break-inside` (`avoid`, `avoid-page`), and the
  legacy `page-break-before`, `page-break-after` (`always`, `avoid`, `left`,
  `right`) and `page-break-inside: avoid` they replace; `orphans`, `widows`;
  `volume-break-before`
  and `volume-break-after` (`auto`, `always`, `prefer`, `avoid`) and
  `volume-break-inside` (`auto`, `avoid`), between pages
- **Named pages:** `page: <name>` puts a block on pages of that name, styled by
  `@page <name>` with its own size, margins and margin boxes; a change of page starts
  a page, and `auto` is the page of the nearest ancestor with one
- **Named strings:** `string-set` (print page numbers in the margin), and
  `string(name, ...)` with `first`, `start`, `last`, `start-except-last` and
  `last-except-start`, each also with `page-` before it, and CSS GCPM's
  `first-except`: nothing on the page that sets the string, for a running head left
  off the page of its heading
- **Volumes:** `@volume`, `@volume:first`, `@volume:last` and `@volume:nth(<n>)`
  with `max-length`, `min-length`, `@begin` and `@end`; `flow: <name>` moves elements into a flow that `@begin` or
  `@end` places in each volume, all of them with `flow(name)` or `flow(name,
  document)`, those that would be in the volume with `flow(name, volume)`, such as
  the notes of the volume's chapters; `-louis-references: volume` on an element leaves
  out its child blocks whose references all point outside the volume: on a list,
  the entries; on the front matter, a whole contents list with its heading
- **Contents lists:** `@-louis-contents <id> { headings: h1, h2 }` adds a list made
  from the headings as the first child of the root element: `ol` (`list` in
  DTBook), `li`, and `a` with an `href` to the heading and a copy of its content.
  The list has the rule's id, and each selector in `headings` is a level, the
  first level 1. Headings without an `id` get one. Style, move and filter the list
  with ordinary rules, for example `#toc { flow: contents; -louis-references:
  volume }` and `#toc a::after { content: " " leader("⠄") " "
  target-counter(attr(href), page) }`

There is no built-in stylesheet, as browsers have for HTML, since the input can be
any XML; `css/html.css` and `css/dtbook.css` are there to import. Without them,
nothing resets the `list-item` counter, so a nested list continues the numbering of
the list around it, as CSS specifies. To number each list from 1, as browsers do,
reset it on the list elements, as `css/html.css` does: `ol, ul { counter-reset:
list-item }`. `css/html.css` numbers `ol` items as their `type` says and gives `ul`
items no marker, leaving bullets to the sheet that imports it; `css/dtbook.css`
does the same for `list type="ol"` by its `enum`, and `ul` and `pl`.

Tables have no layout of their own: both sheets put each row on a line, its cells
separated by "; ". Another separator takes one rule, such as
`* + td::before, * + th::before { content: ", " }`.

## Development

    cargo build --release
    cargo test

The tests run fixtures per stage under `tests/<stage>/<name>/`: `input.xml` (or
`input.html`),
`style.css`, a small `table.utb` where translation is involved, and
`expected.txt`. Every fixture runs; one whose output differs gets it in
`actual.txt` next to `expected.txt` (ignored by git), and the test fails naming all
of them. `BLESS=1 cargo test` writes the output to `expected.txt` instead, to review
with `git diff`. A fixture's `fixture.toml` gives the command line's options it runs
with, such as `duplex = true`, and `known-failure = "..."` marks output
louis-typeset does not give yet; such a fixture fails the test once it passes.

`cargo bench --bench typeset` times whole runs of the program on generated German
books, the fastest and the median of ten runs each. To compare two versions, run it
on both, on the same otherwise idle machine.

To report a problem or contribute, see [CONTRIBUTING.md](CONTRIBUTING.md); for how
the code is organised, [doc/Architecture.md](doc/Architecture.md).

## Licence

LGPL-2.1-or-later.
