--- show-within-heading paged html ---
#show selector(emph).within(heading): set text(blue)

= Heading with _emphasis_
Body text with _emphasis_.

--- show-within-element-function paged ---
// Element functions have a `within` shorthand.
#show raw.within(figure): set text(red)

Inline `raw` text.
#figure(`raw` + [ body], caption: [Caption with `raw`])

--- show-within-element-function-not-element eval ---
// Error: 2-26 `within()` can only be called on element functions
#(x => x).within(heading)

--- show-within-transformation paged ---
// The ancestor's show rule output, including what it does with its body, is
// within the ancestor.
#show heading: it => block(fill: luma(220), inset: 4pt, it.body)
#show strong.within(heading): it => underline(it.body)

= A *strong* heading
Not a *strong* heading.

--- show-within-label paged ---
#show strong.within(<special>): set text(orange)

#block[Some *strong* text.] <special>
Some *strong* text.

--- show-within-across-layout paged ---
// Content that is laid out later, like a block body or a grid cell, is still
// within the ancestor.
#show emph.within(figure): set text(green)

#figure(
  grid(
    columns: 2,
    gutter: 4pt,
    block(stroke: 0.5pt, inset: 4pt)[_In_ a block],
    rect[_In_ a rect],
  ),
  caption: [Caption _too_],
)
_Outside_ the figure.

--- show-within-list paged ---
// Lists that are grouped from their items still are ancestors because their
// items are shown by the list.
#show strong.within(list): set text(blue)

- A *strong* item
- Another item

Not a *strong* item.

--- show-within-text paged ---
#show selector(regex("\d+")).within(quote): set text(red)
#show selector("fox").within(heading): underline

= The quick fox
The fox has 4 legs.
#quote[The fox has 4 legs.]

--- show-within-nested paged ---
#show figure.within(figure): set block(stroke: 0.5pt + red)
#show strong.within(emph).within(heading): set text(blue)
#show strong.within(heading.within(emph)): set text(red)

= *Strong* and _emphasized *strong*_

#figure(
  figure(rect[Inner], caption: [Inner]),
  caption: [Outer],
)

--- show-within-not-own-ancestor paged ---
// A figure that is shown again by its own show rule is not within itself.
#show figure: it => it
#show figure.within(figure): set block(stroke: 0.5pt + red)
#figure(rect[Only one], caption: [No stroke])

--- show-within-or paged ---
#show selector.or(emph.within(heading), strong): set text(blue)

= _Emphasized_ heading
_Emphasized_ and *strong* text.

--- show-within-matches-query paged ---
// Show rules select the same elements as queries do.
#let selectors = (
  strong.within(selector.or(heading, emph, figure)),
  strong.within(emph).within(heading),
  strong.within(heading).within(emph),
  strong.within(selector(heading).within(emph)),
  selector(emph).within(quote),
  selector(strong).within(<lbl>),
)

#show: body => selectors.enumerate().fold(body, (body, (i, sel)) => {
  show sel: it => [#metadata(i)#it]
  body
})

= #emph[Hi *there*]

What's *up* with *you?*

#figure([Empty], caption: [A *nice* *rect*])

#quote[_Hello_ *there*]

#block[*Labelled*] <lbl>

#context for (i, sel) in selectors.enumerate() {
  test((i, query(metadata.where(value: i)).len()), (i, query(sel).len()))
}

--- show-within-footnote paged ---
// Footnote entries are laid out with the styles of the page, so show rules
// don't consider them within the footnote's ancestors, unlike queries.
#set page(height: 80pt)
#show emph.within(quote): set text(red)
#quote[_Quoted_ #footnote[_Note_]]

--- show-within-par eval ---
// Error: 7-33 show rules cannot select elements within paragraphs
// Hint: 7-33 paragraphs are only formed after their content was shown
// Hint: 7-33 try wrapping the content in a labelled block and selecting within the label instead
#show selector(emph).within(par): set text(red)

--- show-within-par-nested eval ---
// Error: 7-55 show rules cannot select elements within paragraphs
// Hint: 7-55 paragraphs are only formed after their content was shown
// Hint: 7-55 try wrapping the content in a labelled block and selecting within the label instead
#show selector(emph).within(selector.or(heading, par)): set text(red)

--- show-within-before eval ---
// Error: 7-51 this selector cannot be used as an ancestor in show rules
#show emph.within(selector(heading).before(<end>)): set text(red)
