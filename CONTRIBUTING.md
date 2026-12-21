# Contributing to louis-typeset

Thank you for helping. What helps most right now is reports from real use,
followed by the work that goes into understanding a problem. Code comes last,
and this page explains why. First, though, the values the code is held to.

## Core values

louis-typeset began as a quick exploration of what is feasible. To outlive that, it
lives by these values, in this order:

1. **Simplicity, legibility and long-term maintainability.** Code is read far more
   often than it is written, often by someone new to it. Prefer the plain solution
   to the clever one, and the readable one to the fast one, unless a measurement
   shows the difference matters.
2. **No mutation across stages.** Each stage is a pure function of the previous
   stage's result; none changes or reads back a later stage's output. Warnings are
   returned, not printed. Layout-dependent data is a new kind of fact, not a
   back-patch (see [doc/Architecture.md](doc/Architecture.md)).

In practice:

- Name things. A struct with named fields over a tuple whose positions the reader
  must remember.
- Avoid lifetimes and generics a reader has to puzzle out. Refer to document nodes
  by `NodeId`, not by a borrowed node; clone or share (`Rc`) data rather than
  thread a lifetime through several types.
- Less code over more. No abstraction until a second use needs it.
- Each change keeps the fixtures passing and documents itself in `CHANGELOG.md`,
  `README.md` (supported CSS) and `doc/Limitations.md` as it applies.

How the code is laid out and where new logic goes: [doc/Architecture.md](doc/Architecture.md).
How to build and run the tests: [README.md](README.md#development).

## Report what breaks

Open an [issue](https://github.com/liblouis/louis-typeset/issues) for a book that
comes out wrong, CSS that is ignored or misread, or a warning that makes no sense.
A good report is most of the fix. It says:

- **What you did:** the command line (`--table`, `--css`, output format,
  `--duplex`), and the input and stylesheet, or the smallest part of them that
  still shows the problem.
- **What came out, and what you expected.** Give the braille as Unicode braille
  (the default output) and point to the page and line. If liblouisutdml gets it
  right, give its output too.
- **Where it matters to you:** the kind of book, the braille standard, how often
  it happens.

Check [doc/Limitations.md](doc/Limitations.md) first: it lists what is left out
or not done yet. A report that one of those gaps matters to you is still worth
filing; it helps decide what comes next.

## Investigate it, if you can

The most useful contribution after a report is the understanding behind a fix:

- **A fixture.** The tests are directories under `tests/<stage>/<name>/`: an
  `input.xml` (or `input.html`), a `style.css`, the `expected.txt`, and a small `table.utb` where
  translation is involved. A minimal input and stylesheet that show the problem,
  in that shape, is the best start of a fix; `BLESS=1 cargo test` writes what
  louis-typeset gives today, which you can then correct by hand. A
  `fixture.toml` gives the command line's options it needs, named without the
  dashes, such as `duplex = true`. Output louis-typeset should give but does not
  yet goes in as it is, with `known-failure = "..."` in `fixture.toml` saying
  why (an issue number, say): the test passes while the output differs and fails
  once it matches.
- **Which stage is wrong.** The pipeline is parse, style, boxes, translate,
  flow, page, volume. The fixtures of style, boxes, translate, flow and page
  each dump that stage's result, so they show where the output first goes
  wrong; doc/Architecture.md's "where does new logic go?" table says where the
  fix belongs.
- **What the CSS should mean.** For a property or value louis-typeset does not
  read yet, point to where braille CSS or CSS specifies it, and to how the DAISY
  Pipeline or liblouisutdml handles it ([doc/Comparison.md](doc/Comparison.md)).

Sometimes the problem is in the translation, not in the layout. If the braille of
a word is wrong whatever the layout, it belongs to
[louis-rs](https://github.com/liblouis/louis-rs) or to the
[liblouis tables](https://github.com/liblouis/liblouis).

## Code

Pull requests are welcome, but read them as proposals: a worked-out way to fix
the problem, which the maintainer may change or rewrite before it is merged, with
credit to you. Most of what makes a change easy to take is not the code but the
investigation above, so put that in the description.

Before you write code:

- **For anything about design or new CSS, open an issue first**, so we can agree
  on the shape before anyone writes it. A small fix whose place is obvious can go
  straight to a pull request.
- **Read [doc/Architecture.md](doc/Architecture.md)** and follow the values above.
  A change that fits the pipeline, and adds a fixture, is much easier to take.
- **Keep one change per pull request.** Many open pull requests at once each cost
  a review; a few good ones go further.

Before you open it, run:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

and say in the description whether the three sample books, two from
[ebraille-sample-books](https://github.com/sbsdev/ebraille-sample-books) and one
from [Project Gutenberg](https://www.gutenberg.org/ebooks/22367), come out the same
as on `main`, and if not, why:

```sh
louis-typeset --table de-g2.ctb --css css/book.css dtbook/kleinere_novellen/kleinere_novellen.xml
louis-typeset --table en-ueb-g2.ctb --css css/greatpainters.css dtbook/greatpainters/greatpainters.xml
louis-typeset --table de-g2.ctb --css css/verwandlung.css verwandlung.html
```

### Code written with an AI assistant

That's fine. Say so, with an `Assisted-by:` trailer in the commit message that
names the assistant and the model you used, as the Linux kernel asks
([coding assistants](https://docs.kernel.org/process/coding-assistants.html)):

```
Assisted-by: Claude:claude-opus-5-5
```

## How louis-typeset is built

louis-typeset is developed with an AI coding assistant, and commits made with
its help say so in an `Assisted-by:` trailer. Every change is still decided,
reviewed and owned by its maintainer: the assistant drafts, a person
judges. The values above apply to code whoever writes it; they matter more,
not less, when code is cheap to produce.

If something breaks, file an issue. A person reads it, answers it, and
decides what to do about it, with or without the help of AI.

## License

By contributing, you agree that your contribution is licensed under the same
terms as louis-typeset, the GNU Lesser General Public License, version 2.1 or
later (see [README.md](README.md#licence)).
