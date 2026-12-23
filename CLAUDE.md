# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

louis-typeset is a binary crate (for now; a library API may follow) that lays out XML or HTML into paged braille
according to a braille CSS stylesheet, translating with louis-rs. Output is PEF, BRF, or
Unicode braille text. It is an early prototype meant to replace liblouisutdml.

Its core values are in `CONTRIBUTING.md`: simplicity, legibility and long-term
maintainability over performance, and no mutation across stages. Follow them.

## Commands

    cargo build --release
    cargo test                                   # what CI runs, plus the clippy below
    cargo clippy --all-targets -- -D warnings    # CI fails on any warning
    cargo test flow::tests::fixtures             # one stage's fixtures (boxes, style, translate, flow, page)
    cargo bench --bench typeset                  # times whole runs on generated books
    BLESS=1 cargo test                           # rewrite expected.txt; review with git diff

The binary uses the liblouis tables built into louis-rs unless `LOUIS_TABLE_PATH` is set;
the tests use neither, since fixtures carry their own `table.utb`:

    louis-typeset --table de-g2.ctb --css css/book.css -o book.pef book.xml   # or -O pef|brf|unicode, --duplex
    louis-typeset --layout continuous --cells-per-line 40 --table de-g2.ctb --css css/book.css -O brf book.xml

## Tests

Tests are fixtures, not per-function unit tests. Each stage module has one
`#[test] fn fixtures()` that runs every directory under `tests/<stage>/<name>/`
(`input.xml` or `input.html`, `style.css`, `expected.txt`, and `table.utb` — a small table without
includes — where translation is involved). `expected.txt` is the stylesheet's
warnings (`warning: ...`) then the stage's dump, with braille as braille ASCII and each
line ending in `|` (`fixtures::ascii`). A differing fixture writes `actual.txt` next to
`expected.txt` (git-ignored) and the test names all failures. To add a case, add a
fixture directory and bless it. A fixture may hold a `fixture.toml`: the command
line's options it runs with, named without the dashes (`duplex = true`,
`layout = "continuous"`, `cells-per-line = 20`), and `known-failure = "..."`, saying
why its hand-written `expected.txt` is not met yet: `BLESS` leaves it alone, and the test fails once it passes, so the marker gets
removed. The harness is `src/fixtures.rs`.

## Architecture

Read `doc/Architecture.md` before non-trivial changes; it has the full pipeline diagram
and a "where does new logic go?" table. The essentials:

Pipeline: `css.rs` (parse) → `style.rs` (`Styles::compute`: cascade, counters, generated
content, named strings, targets) → `boxes.rs` (`Block::build`: box tree of blocks and runs
of inline segments) → `translate.rs` (one louis-rs call per run)
→ `flow.rs` (lines) → `page.rs` (`paginate`, and `typeset` which drives everything) →
`volume.rs` (split into volumes, per-volume `@begin`/`@end` flows) → `pef.rs` / `brf.rs`
/ `page::dump`. `--layout continuous` replaces pagination and volumes with
`page::continuous`, one stream of lines.

Rules that span modules:

- **Stages are pure.** Each is a function from the previous stage's result; no stage
  mutates or reads back a later stage's output. Warnings are returned alongside results,
  never printed inside stages (so tests can check them).
- **Facts and the fixpoint.** Anything only layout knows (e.g. the page a target lands
  on) is a `Facts` entry from the previous pass. `typeset` reruns translate → flow →
  paginate until facts stop changing (at most `PASSES` = 5). The box tree is built once.
  New layout-dependent data becomes a new kind of fact, not a back-patch.
- **A run is the unit of translation**, so contractions span inline element boundaries.
  Line breaking uses `Braille`'s recorded break/hyphenation positions, never blank cells.
  Hyphenation points are kept only where no translation rule spans them. A forced
  line break (`white-space: pre-line`) is translated with the rest of the run, as a
  space, so an emphasized listing is one passage; the run is split into separate calls
  only at a forced line break a translation rule would span.
- **Leaders** are a single private-use placeholder cell (`0xF0000 + index`) through
  translation and line breaking; `flow.rs` expands them.
- CSS declarations are stored as name + value text (braille CSS ≠ print CSS) and read by
  `style.rs`/`page.rs`. Unsupported CSS is dropped with a warning. The supported subset
  is documented in README.md — update it when adding properties.

## Project docs to keep in step

- `doc/Limitations.md`: what is left out, not done yet, or still open; update it when
  closing a gap or knowingly leaving one.
- `doc/Cookbook.md`: common braille layouts and the CSS for each, with samples of real
  output that no test checks; update it when a change to accepted CSS, `css/html.css`
  or the layout affects a recipe, or makes one possible that it calls not possible yet.
- `CHANGELOG.md`: add entries under `## [Unreleased]` (cargo-release rewrites it; see
  `release.toml`). While it is binary-only, versioning follows changes to CLI options and
  accepted CSS (revisit `release.toml`'s comment once a library API exists).
- `doc/adr/`: Org-mode ADRs; copy `0000-template.org` to the next number and update the
  table in `doc/adr/README.org`. The founding design is louis-rs's ADR-0017.
- `css/book.css` and `css/greatpainters.css` are the stylesheets for two sample books
  (from sbsdev/ebraille-sample-books), both importing `css/dtbook.css`, and
  `css/verwandlung.css` for a third, Project Gutenberg's HTML5 *Die Verwandlung*
  (fetched as its first lines say), importing `css/html.css`; changes are checked by
  diffing their full output before and after.
