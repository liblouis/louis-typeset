# Architecture

How louis-typeset turns an XML or HTML document and a braille CSS stylesheet into pages of
braille: the stages, the concepts they share, and where new logic belongs. The *why*
behind the design is in louis-rs's
[ADR-0017](https://github.com/liblouis/louis-rs/blob/main/doc/adr/0017-braille-formatter.org);
[Limitations.md](Limitations.md) lists what is not done yet. The doc comments of each
module have the details.

Each stage is a function from the result of the one before to a new value: no stage
changes what an earlier one built. Where a later stage needs something only it can
find out, such as the page an element lands on, the whole layout runs again with that
knowledge instead of patching the pages it already made.

## One book, end to end

```
style.css ──css::parse──▶ Stylesheet ─┐
                                      ├─ Styles::compute ─▶ Styles
input ────xmloxide───▶ Document ────┘                       │
                                                              ▼
                        ┌──────── Block::build ─▶ box tree (blocks, runs of segments)
                        │                              │
                        │   facts ─▶ translate ─▶ braille per run ─▶ flow ─▶ lines
   repeated until the   │                                                     │
   facts settle (≤ 5)   └──────────────── facts ◀── paginate ◀────────────────┘
                                                              │
                                        volume::split ─▶ ranges of pages
                                                              │
               per volume: @begin flows ─▶ front pages, the book's pages, @end flows
                                                              │
                                          pef / brf / text dump ─▶ output
```

1. **Parsing** (`css.rs`): `cssparser` reads the stylesheet into style rules, `@page`
   rules and `@volume` rules. Declarations are kept as a name and the text of the value,
   since braille CSS values are not print CSS values; `style.rs` and `page.rs` read them.
   Selectors are parsed and matched with `selectors` against the document's elements.
   The document is parsed with `xmloxide` and read through its API, by `NodeId`.
   `dom::parse` (XML) replaces entity references by their content and joins adjacent
   text and CDATA into one text node; `dom::parse_html` parses HTML as the HTML
   standard does and puts HTML elements in the XHTML namespace, which xmloxide does
   not; `dom::lang` is an element's `xml:lang`, or `lang` in HTML; `dom::attribute` looks an attribute up by namespace
   as well as name, which xmloxide's own `attribute` does not.
   Before the cascade, `contents::generate` adds the lists of `@-louis-contents`
   to the document, which it takes by value and returns (ADR-0002); every later
   stage sees the lists as ordinary elements.
2. **The cascade** (`style.rs`, `Styles::compute`): one walk over the document gives
   every element its computed `Style`, by specificity, source order and `!important`,
   with inheritance. The same walk computes the counters, so `::before`, `::after` and
   `::marker` get their content as `Generated` parts: text, references (a page, the
   volume, the count of volumes) and leaders. It also records the named strings each
   element sets and the elements references point to.
3. **The box tree** (`boxes.rs`, `Block::build`): blocks and, between them, runs of
   inline segments, as CSS's anonymous block boxes. White space is collapsed here,
   and with `white-space: pre-line` or `pre-wrap` a newline becomes a forced line
   break; `pre-wrap` also keeps every space.
   Elements with a `flow` are left out of the book; `Block::build_flow` builds a named
   flow instead. Elements that set named strings or that references point to leave an
   anchor in their run.
4. **Translation** (`translate.rs`): each run is translated with one call to louis-rs,
   so a contraction can span element boundaries, and the braille is split back to the
   segments with `output_positions`. Emphasis comes from `text-transform`, and text with
   `text-transform: none` is braille already, kept as it is between calls. References
   become their numbers, as far as the facts know them, and are translated with the text
   around them; a leader becomes one placeholder cell. The result is a `Braille` per run:
   its cells, where a line may break, where a word may be hyphenated, the anchors and the
   leaders.
5. **Flow** (`flow.rs`): the translated tree into `Line`s of a page's width. Lines break
   greedily at the break points of the translation, hyphenating a word that does not fit.
   Margins collapse; indents, alignment and leaders are applied, and `line-height` adds
   blank lines after each line of a run. Each line carries its
   `Marks` (named strings set and targets starting on it) and whether a page may end
   after it, from keeps, `orphans` and `widows`. Forced page breaks are lines of their own.
6. **Pagination** (`page.rs`, `paginate`): the lines into pages of the `@page` size, ending
   a page early at the last line one may end after. A line on a last line shared with
   `@bottom-right` (no bottom margin) that does not fit is broken again shorter with
   the rest of its run, by `flow::rebreak` on the `Origin` the line carries, or
   carried to the next page. Margin boxes are filled from the page
   number, the volume and the named strings, and translated. Double-sided, a break to a
   side inserts a blank page. Each page is of the named page of its first line, which
   carries it from its block's `page`. Pagination returns the pages, which pages follow a forced
   break, and the facts: the page each target is on, and the page each element in a
   named flow would be on.
7. **The fixpoint** (`page.rs`, `typeset`): steps 4 to 6 run again with the facts of the
   pass before, the first pass with none, until the facts no longer change, at most
   `PASSES` (5) times; otherwise a warning. The box tree is built once.
8. **Volumes** (`volume.rs`): the book's pages are split into volumes by a dynamic
   programme: the fewest volumes within `max-length`, at least `min-length` where
   possible, one starting at every forced volume break, then the cheapest starts
   (`volume-break-*: prefer` before chapter starts before mid-chapter, `avoid` only if
   need be), then the most even lengths. Each line carries whether a volume may break
   before it, and pagination gives that for each page's start.
   The book is paginated once more so margin boxes can show the volume number. Then each
   volume gets its front and back matter: the flows `@begin` and `@end` name, built for
   that volume (with `flow(name, volume)`, of the elements the facts put in it),
   translated, flowed and paginated on their own pages, numbered from 1.
9. **Output**: `pef.rs` writes PEF, one `<volume>` per volume; `brf.rs` writes BRF in a
   braille encoding with louis-rs's `Encoder`; `page::dump` writes Unicode braille text.

With `--layout continuous`, `page::continuous` takes the place of steps 6 to 8: the
flows of `@begin`, the body and the flows of `@end` are translated and flowed, in
lines of `--cells-per-line` cells, and joined into one stream, with no pages, no
fixpoint and no volumes. The stylesheet is parsed for that layout, so that its
media queries see `overflow-block: scroll`.

## Concepts

**`Stylesheet`, `Style`, `Styles`.** The parsed stylesheet: style rules with typed
declarations, the `@page` rules (plain, `:left`, `:right` and named), and the `@volume`
settings. A `Style` is one element's computed values, read through accessors; `Styles`
holds a `Style` per element and per pseudo-element, the generated content, the named
strings and the targets. A declaration outside the supported subset is dropped with a
warning, as CSS drops invalid declarations.

**Generated content, `Reference`.** What `content` produces: text, a `Reference` (the page
of an element by id, the volume, the count of volumes) with its counter style, or a leader.
References are resolved late, in translation, since their numbers depend on layout.

**Block, run, segment, inline.** A `Block` is an element laid out as a block; its children
are blocks and runs. A run is a block's inline content up to its next child block, a list
of `Inline`s: a text `Segment` (its element, pseudo-element and text), a reference, a
leader, or an anchor. A run is the unit of translation. `Block` is generic over the run
type, so `map_runs` turns a tree of runs into a tree of `Braille` without rebuilding it.

**`Braille`.** A translated run: its cells, and positions into them: the ranges of the
spaces a line may break at (empty for a zero width space), the hyphenation points, the anchors and the leaders. Line
breaking works on these positions, not on blank cells, since a blank cell is not
necessarily a word gap.

**Hyphenation point.** Found in the text, from soft hyphens or the `hyphenation` crate's
patterns by `xml:lang`, and kept only where no translation rule spans it, so a broken
word's braille is the same as the whole word's. The halves are never translated apart.

**Forced line break.** A newline under `white-space: pre-line` or `pre-wrap`. Translation
translates it with the rest of the run, as a space, so that emphasis over several lines
is one passage; but where a rule would translate it together with a neighbour, it ends
the text a rule may translate, and the text on either side is translated in calls of
its own. It is a break point where line breaking always starts a new line.

**Placeholder cell.** A leader is one cell from the private use area (`0xF0000` plus its
index) in the braille, so translation and line breaking treat it as one character;
flow expands it to the leader's cells up to the right margin.

**`Line`, `Mark`.** A line of cells with its marks, whether a page may end after it,
and, for a line of a run, its `Origin` (the run, how it is laid out, and where the line
starts), or a forced page break. The origin borrows the translated tree, so pagination
can break a line again without a stage reading back a later one's output. Marks are how pagination learns, without looking back at the
tree, which named strings are set and which targets start on a line.

**`Page`.** The page geometry and margin boxes from the `@page` rules for one kind of
page: `Page::from_rules` cascades the rules without a name, then `:left`/`:right`, then
`:first`/`:blank`, then the named ones, into margin boxes by side and by kind of page:
plain, the first of a volume, or blank. A blank page has a number, and the margin boxes
of `:blank`.

**`Facts`.** What layout found out that an earlier stage needs: the page number of each
target, by id, and of each element in a named flow, where it would be. The fixpoint runs until a pass finds the facts it was given.

**`Volume`, `Area`.** A volume is its pages, each a list of lines. An `Area` is
`@begin` or `@end`: the flows it places and the named page they go on. `@volume:first`,
`@volume:last` and `@volume:nth(<n>)` give the first, the last and the nth volume their
own lengths and areas.

**Warnings.** Every stage that can meet something it does not support returns warnings
next to its result instead of printing them, so the stages stay pure and the tests can
check them.

## Where does new logic go?

| The logic depends on...                                         | Put it in                                     |
|-----------------------------------------------------------------|-----------------------------------------------|
| a new CSS property or value                                     | `style.rs` (`Declaration`, `Style`)           |
| elements added to the document, such as a generated list        | `contents.rs`, before the cascade             |
| new syntax: an at-rule, a selector, a pseudo-element            | `css.rs`                                      |
| the document structure, what is a block and what is left out    | `boxes.rs`                                    |
| the text and the table: emphasis, breaks, hyphenation           | `translate.rs`                                |
| the width of a line: wrapping, margins, alignment, keeps        | `flow.rs`                                     |
| the height of a page: page breaks, margin boxes, named strings  | `page.rs` (`paginate`)                        |
| where something ends up, needed before layout                   | a new kind of fact, resolved by the fixpoint  |
| the volume a page is in                                         | `volume.rs`, or the per-volume step of `typeset` |
| an output format                                                | a module of its own, from `Vec<Volume>`       |

The rule behind the seventh row: a stage never reads back the result of a later one. If
the line breaking needs to know a page number, that number is a fact from the previous
pass, and the layout runs again until it holds.

## Tests

Each stage has fixtures under `tests/<stage>/<name>/`: `input.xml` (or `input.html`), `style.css`, a small
`table.utb` without includes where translation is involved, and `expected.txt`, the
stylesheet's warnings and what the stage prints, with braille written as braille ASCII.
A fixture may also hold a `fixture.toml`, with the command line's options it runs
with and a `known-failure` for output louis-typeset should give but does not yet.
The fixtures of a stage run in one test, which writes a differing output to `actual.txt`
and names every fixture that differs; `BLESS=1` writes it to `expected.txt` instead,
except for a known failure, which fails the test once it passes. The
sample books are checked by comparing their whole output before and after a change.

## Further reading

- [ADR-0017](https://github.com/liblouis/louis-rs/blob/main/doc/adr/0017-braille-formatter.org):
  the decisions, the prior art in the DAISY Pipeline, liblouisutdml, Apache FOP and Dotify,
  and where the prototype departs from the plan.
- [Limitations.md](Limitations.md): what is left out, not done yet, or still open.
- [README.md](../README.md): the options and the CSS it supports.
- louis-rs's [Architecture](https://github.com/liblouis/louis-rs/blob/main/doc/Architecture.md):
  how the translation itself works.
