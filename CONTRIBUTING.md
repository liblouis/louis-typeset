# Contributing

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

## How louis-typeset is built

louis-typeset is developed with an AI coding assistant, and commits made with
its help say so in an `Assisted-by:` trailer. Every change is still decided,
reviewed and owned by its maintainer: the assistant drafts, a person
judges. The values above apply to code whoever writes it; they matter more,
not less, when code is cheap to produce.

If something breaks, file an issue. A person reads it, answers it, and
decides what to do about it, with or without the help of AI.
