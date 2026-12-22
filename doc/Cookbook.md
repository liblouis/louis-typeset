# Cookbook

Common braille layouts and the CSS for them, starting from what you want to see on
the page. Every property mentioned here is described in the README's
[Supported CSS](../README.md#supported-css); what cannot be done yet is in
[Limitations.md](Limitations.md).

| I want to…                                                 | CSS                                                      |
|------------------------------------------------------------|----------------------------------------------------------|
| [set the page size](#page-size)                            | `@page`, `size`                                          |
| [number the braille pages](#braille-page-numbers)          | `@top-right`, `@bottom-right`, `counter(page)`           |
| [show the print page number](#print-page-numbers)          | `string-set`, `string()`                                 |
| [have a running head](#running-heads)                      | `string-set`, `string(name, first-except)`               |
| [print double-sided](#double-sided-pages)                  | `@page :left`, `:right`, `:blank`, `break-before: right` |
| [indent or separate paragraphs](#paragraphs)               | `text-indent`, `margin-top`                              |
| [centre, indent or underline headings](#headings)          | `text-align`, `margin-left`, `-louis-underline`          |
| [keep things on one page](#keeping-things-together)        | `break-after`, `break-inside`, `orphans`, `widows`       |
| [lay out lists](#lists)                                    | `margin-left`, `text-indent`, `list-style-type`          |
| [lay out verse](#verse)                                    | `margin-left`, `text-indent`                             |
| [keep the line breaks of an address or listing](#line-breaks) | `white-space`, `text-indent: … each-line`             |
| [lay out tables](#tables)                                  | `content` on `td::before`                                |
| [draw a box around text](#boxes)                           | `border-top`, `border-bottom`                            |
| [describe pictures](#pictures)                             | `img::after`, `attr(alt)`                                |
| [mark emphasis and computer braille](#emphasis-and-computer-braille) | `text-transform`                               |
| [turn hyphenation on or off](#hyphenation)                 | `hyphens`                                                |
| [make a contents list](#contents-list)                     | `@-louis-contents`, `leader()`, `target-counter()`       |
| [split a book into volumes](#volumes)                      | `@volume`, `flow`, `-louis-references`                   |
| [put notes at the end of the volume](#notes)               | `flow`, `@end`                                           |
| [lay out for a braille display](#braille-displays)         | `@media (overflow-block: scroll)`                        |

## Before you start

The recipes are for HTML and go in a stylesheet of your own, after an import of
[css/html.css](../css/html.css), which already has sensible defaults for many of them:

```css
@import "html.css";
```

For DTBook import [css/dtbook.css](../css/dtbook.css) instead and change the names in
the selectors, for example `list` for `ol` and `ul`. For BANA's formats, try
[css/bana.css](../css/bana.css) first.

    louis-typeset --table en-ueb-g2.ctb --css my.css book.html | less

Lengths are numbers of cells and lines, without a unit. Braille standards often name
the cell where a paragraph's first line starts and the cell where its runovers (the
other lines) start. In CSS, `margin-left` moves all lines and `text-indent` moves the
first one from there, so "first line in cell *a*, runovers in cell *b*" is
`margin-left: b − 1; text-indent: a − b`:

| Cells | CSS                                  | Typical use         |
|-------|--------------------------------------|---------------------|
| 1-1   | `margin-left: 0; text-indent: 0`     | blocked paragraph   |
| 3-1   | `margin-left: 0; text-indent: 2`     | indented paragraph  |
| 1-3   | `margin-left: 2; text-indent: -2`    | list item           |
| 3-5   | `margin-left: 4; text-indent: -2`    | nested list item    |
| 5-5   | `margin-left: 4; text-indent: 0`     | cell-5 heading      |

The samples are in contracted UEB on lines of 30 cells. Unless they are about the page,
they leave out its first line, with the page number.

## Page size

Cells per line, then lines per page:

```css
@page { size: 32 28 }
```

## Braille page numbers

At the top right, on a line of its own, which `margin-top` makes room for.
`html.css` does this already:

```css
@page {
  margin-top: 1;
  @top-right { content: counter(page) }
}
```

At the bottom right instead. With `margin-bottom: 0` the text shares the last line with
the number, and the blanks in `content` are the least gap between them:

```css
@page {
  margin-bottom: 0;
  @top-right { content: none }
  @bottom-right { content: "   " counter(page) }
}
```

    ⠯⠀⠝⠕⠃⠕⠙⠽⠀⠔⠀⠮⠀⠧⠊⠇⠇⠁⠛⠑⠀⠀⠀⠀⠀⠀⠀⠀⠼⠁

For a line of its own, use `margin-bottom: 1`. The first line is still kept for the print
page number.

## Print page numbers

The number is in the document, at the place where the print page starts. Hide it there,
remember it as a named string, and show that string in the margin:

```css
.pagebreak { display: none; string-set: print-page attr(title) }
@page {
  @top-left { content: string(print-page) }
}
```

This is for `<span class="pagebreak" title="12"></span>`. `html.css` has it for the
page breaks of EPUB, and `dtbook.css` for DTBook's `pagenum`. The print page is on the
left here, the braille page on the right:

    ⠼⠁⠃⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠼⠁

If several print pages start on one braille page, the first is shown;
`string(print-page, last)` shows the last.

## Running heads

The chapter's title at the top of each page but the one the chapter starts on:

```css
h1 { string-set: chapter content() }
@page {
  @top-center { content: string(chapter, first-except) }
}
```

    ⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠠⠮⠀⠍⠊⠇⠇⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠼⠃

To have it on that page too, leave out `, first-except`.

## Double-sided pages

Run louis-typeset with `--duplex`. Chapters start on a right page, and the page number
is on the outer edge of each page. A page left blank before a chapter shows nothing:

```css
h1 { break-before: right }
@page :left {
  @top-left { content: counter(page) }
  @top-right { content: none }
}
@page :right {
  @top-left { content: none }
  @top-right { content: counter(page) }
}
@page :blank {
  @top-left { content: none }
  @top-right { content: none }
}
```

For chapters that start on the next page, whichever side it is, use
`break-before: page`.

## Paragraphs

Indented, without blank lines between them (3-1):

```css
p { text-indent: 2; margin-top: 0 }
```

    ⠀⠀⠠⠮⠀⠗⠊⠧⠻⠀⠗⠁⠝⠀⠎⠇⠪⠇⠽⠀⠏⠁⠌⠀⠮⠀⠕⠇⠙
    ⠍⠊⠇⠇⠀⠯⠀⠝⠕⠃⠕⠙⠽⠀⠔⠀⠮⠀⠧⠊⠇⠇⠁⠛⠑

Blocked, with a blank line before each (1-1):

```css
p { text-indent: 0; margin-top: 1 }
```

As in print CSS, the larger of two margins that meet counts, not their sum.

## Headings

A centred and underlined main heading, with at least three blank cells on either side
and a blank line after it, and a second level in cell 5 with a blank line before it:

```css
h1 {
  text-align: center;
  margin-left: 3;
  margin-right: 3;
  margin-bottom: 1;
  -louis-underline: ⠒;
}
h2 { margin-left: 4; margin-top: 1 }
```

    ⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠠⠮⠀⠍⠊⠇⠇
    ⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠀⠒⠒⠒⠒⠒⠒⠒

    ⠀⠀⠠⠭⠀⠴⠀⠕⠇⠙⠲

    ⠀⠀⠀⠀⠠⠮⠀⠗⠊⠧⠻
    ⠀⠀⠠⠭⠀⠴⠀⠎⠇⠪⠲

`-louis-underline` is as wide as the text. For a line as wide as the page, within the
margins, use `border-bottom: ⠒`.

## Keeping things together

```css
/* a heading stays with the text after it */
h1, h2, h3 { break-after: avoid }
/* a block is not divided between pages */
blockquote { break-inside: avoid }
/* at least two lines of a paragraph at the bottom and at the top of a page */
p { orphans: 2; widows: 2 }
```

## Lists

Items with their runovers two cells further in (1-3), and each nested list two cells
further in than the one around it. `html.css` does this and numbers `ol`; it leaves the
bullets to you:

```css
li { margin-left: 2; text-indent: -2 }
ul { list-style-type: "• " }
```

    ⠼⠁⠲⠀⠠⠮⠀⠗⠊⠧⠻⠀⠗⠁⠝⠀⠎⠇⠪⠇⠽⠀⠏⠁⠌⠀⠮
    ⠀⠀⠕⠇⠙⠀⠍⠊⠇⠇
    ⠼⠃⠲⠀⠠⠝⠕⠃⠕⠙⠽⠀⠗⠑⠍⠑⠍⠃⠻⠫
    ⠀⠀⠸⠲⠀⠱⠕⠀⠸⠓⠀⠃⠥⠊⠇⠞⠀⠮⠀⠍⠊⠇⠇⠀⠕⠗⠀⠱⠢

The bullet is translated by the table, so it suits the braille code. Other markers:
`none`, `lower-alpha`, `upper-roman` and so on.

## Verse

Each line of verse in cell 3, its runovers in cell 5, and a blank line around the poem:

```css
.poem { margin-left: 2; margin-top: 1; margin-bottom: 1 }
.line { display: block; margin-left: 2; text-indent: -2 }
```

    ⠀⠀⠠⠮⠀⠗⠊⠧⠻⠀⠗⠁⠝⠀⠎⠇⠪⠇⠽⠀⠏⠁⠌⠀⠮⠀⠕⠇⠙
    ⠀⠀⠀⠀⠍⠊⠇⠇
    ⠀⠀⠯⠀⠝⠕⠃⠕⠙⠽⠀⠅⠝⠑⠺

This needs an element around each line. If the lines end with `<br>`, see the next
recipe.

## Line breaks

`html.css` breaks the line at `<br>`. With `each-line`, every line after such a break
starts in cell 1 and only the runovers in cell 3, so they can be told apart:

```css
address { margin-left: 2; text-indent: -2 each-line }
```

    ⠠⠮⠀⠠⠕⠇⠙⠀⠠⠍⠊⠇⠇⠀⠠⠞⠗⠁⠙⠬⠀⠠⠉⠕⠍⠏⠁⠝⠽
    ⠀⠀⠷⠀⠠⠇⠕⠝⠙⠕⠝
    ⠼⠁⠃⠀⠠⠗⠊⠧⠻⠀⠠⠌⠗⠑⠑⠞

To break at the newlines of the document as well, add `white-space: pre-line`; to also
keep its spaces, as in a program listing, `white-space: pre-wrap`.

## Tables

Each row is on a line of its own, with its cells separated by "; ". For another
separator:

```css
* + td::before, * + th::before { content: ", " }
```

    ⠠⠐⠝⠂⠀⠠⠁⠛⠑⠂⠀⠠⠞⠪⠝
    ⠠⠁⠝⠝⠁⠂⠀⠼⠉⠙⠂⠀⠠⠃⠻⠝
    ⠠⠃⠜⠹⠕⠇⠕⠍⠑⠺⠂⠀⠼⠛⠂⠀⠠⠺⠔⠞⠻⠹⠥⠗⠀⠝⠑⠜
    ⠀⠀⠠⠵⠥⠗⠊⠡

Aligned columns are [not possible yet](Limitations.md#tables).

## Boxes

A line above and one below the text, with a blank line around them:

```css
aside {
  margin-top: 1;
  margin-bottom: 1;
  border-top: ⠶;
  border-bottom: ⠛;
}
```

    ⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶⠶
    ⠀⠀⠠⠍⠔⠙⠀⠮⠀⠗⠊⠧⠻⠲
    ⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛

Lines at the left and right are [not possible yet](Limitations.md#not-yet).

## Pictures

The picture's alternative text, with a label:

```css
img { display: block; margin-top: 1; margin-bottom: 1 }
img::after { content: "Picture: " attr(alt) }
```

    ⠠⠏⠊⠉⠞⠥⠗⠑⠒⠀⠠⠁⠝⠀⠕⠇⠙⠀⠍⠊⠇⠇⠀⠃⠽⠀⠁
    ⠗⠊⠧⠻

To leave pictures out, use `img { display: none }`.

## Emphasis and computer braille

`text-transform` names an emphasis class of the translation table, so which names there
are depends on the table:

```css
em { text-transform: italic }
strong { text-transform: bold }
/* computer braille */
code { text-transform: computer_braille }
/* braille already, not to be translated */
.braille { text-transform: none }
```

## Hyphenation

```css
/* hyphenate paragraphs, but not headings */
p { hyphens: auto }
h1, h2, h3 { hyphens: none }
```

`auto` needs to know the language: `<html lang="de">`, or `xml:lang` in XML.
`manual` breaks words only at the soft hyphens in the text.

## Contents list

Made from the headings, each with a line of guide dots and its braille page number, on
pages of its own before the text:

```css
@-louis-contents toc { headings: h1, h2 }
#toc { break-after: right }
#toc, #toc ol { list-style-type: none }
#toc a::after { content: " " leader("⠄") " " target-counter(attr(href), page) }
```

    ⠠⠮⠀⠍⠊⠇⠇⠀⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠀⠼⠃
    ⠀⠀⠠⠮⠀⠗⠊⠧⠻⠀⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠀⠼⠉
    ⠠⠮⠀⠧⠊⠇⠇⠁⠛⠑⠀⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠄⠀⠼⠙

If the document has a contents list already, leave out `@-louis-contents` and use the
last rule with that list's own selector.

## Volumes

Volumes of at most 80 pages, not counting what `@begin` and `@end` add. Each starts with the title page, saying which volume it
is, and the contents of that volume only:

```css
@-louis-contents toc { headings: h1, h2 }
@volume {
  max-length: 80;
  min-length: 40;
  @begin { content: flow(title) flow(contents) }
}
h1 { break-before: page; volume-break-before: prefer }

.title { flow: title }
.title::after {
  display: block;
  content: "Volume " counter(volume) " of " counter(volumes);
}

#toc { flow: contents; -louis-references: volume }
#toc, #toc ol { list-style-type: none }
#toc a::after { content: " " leader("⠄") " " target-counter(attr(href), page) }
```

`flow` takes an element out of the text, and `@begin` puts it at the start of every
volume. `prefer` has a volume start with a chapter where the lengths allow it.

## Notes

At the end of the volume that refers to them:

```css
.note { display: block; flow: notes }
@volume {
  @end { content: flow(notes, volume) }
}
```

The note must be in the document near its reference, since the volume is that of the
note's own place. A note after the paragraph that refers to it, or at the foot of the
page, is [not possible yet](Limitations.md#footnotes-at-the-foot-of-the-page), unless
the document has it in that place.

## Braille displays

With `--layout continuous` the output is one stream of lines, without pages, and
`@page` and page breaks have no effect. Rules for only one of the layouts go in a media
query, so that one stylesheet does for both:

```css
/* on a display, blank lines set chapters apart */
@media (overflow-block: scroll) {
  h1 { margin-top: 2 }
}
/* on paper, a new page does */
@media (overflow-block: paged) {
  h1 { break-before: page }
}
```
