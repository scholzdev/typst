// Test revoke rules. Unset rules are tested in `unset.typ`.

--- revoke-show paged ---
// Both kinds of show rules are revoked.
#show raw: set text(red)
#show raw: it => box(stroke: 1pt, inset: 2pt, it)
`before`
#[
  #revoke raw
  `revoked`
]
`after`

--- revoke-show-rule-after paged ---
// Rules after the revoke rule still apply.
#show strong: set text(red)
#revoke strong
*default*
#show strong: set text(blue)
*blue*

--- revoke-show-where paged ---
// A selector with fields revokes rules defined without them, but only for the
// matching elements.
#show heading: set text(red)
#show heading: it => underline(it)
#revoke heading.where(level: 1)
= Default
== Red and underlined

--- revoke-show-where-rule paged ---
// Revoking without fields also revokes rules with fields.
#show heading.where(level: 1): set text(red)
= Red
#revoke heading
= Default

--- revoke-show-nested paged ---
// Revoke rules apply to the rest of their scope, also to nested scopes.
#show emph: set text(red)
_red_
#[
  _red_
  #revoke emph
  _default_
  #[
    #show emph: set text(blue)
    _blue_
  ]
  _default_
]
_red_

--- revoke-show-in-code paged ---
#show emph: set text(red)
#{
  emph[red]
  revoke emph
  emph[default]
}

--- revoke-show-in-show-rule paged ---
// Revoke an outer rule inside of matching elements.
#show underline: set text(red)
#show link: it => { revoke underline; it }
#underline[red] and #link("https://typst.org")[#underline[default]]

--- revoke-show-in-show-set-rule paged ---
// The same, as a show-set rule.
#show underline: set text(red)
#show link: revoke underline
#underline[red] and #link("https://typst.org")[#underline[default]]

--- revoke-show-same-element paged ---
// A revoke rule in a show-set rule also revokes rules for the element itself.
#show heading: set text(red)
#show heading: it => [#it.body!]
#show heading.where(level: 2): revoke heading
= Red!
== Default

--- revoke-show-same-element-later-rules paged ---
// Rules defined after the show-set rule still apply to the element.
#show heading: it => [Lost]
#show heading.where(level: 2): revoke heading
#show heading: it => [(#it.body)]
#show heading: it => [<#it>]
== X

--- revoke-show-in-show-set-rule-later-rules paged ---
// Rules defined after the show-set rule also apply to its descendants.
#show strong: set text(red)
#show emph: revoke strong
#show strong: set text(size: 14pt)
_Default and *large*_

--- revoke-show-builtin paged ---
// Built-in show rules stay.
#show heading: set text(red)
#show heading: it => [Custom]
#show raw: set text(blue)
#revoke heading
#revoke raw
= Bold
`monospace`

--- revoke-show-regex paged ---
#show "a": set text(red)
#show regex("b+"): it => [(#it)]
abba
#[
  #revoke "a"
  abba
  #revoke text
  abba
]
abba

--- revoke-show-regex-partial paged ---
// A string selector only revokes rules that match the same text.
#show regex("[a-z]+"): set text(red)
#revoke "foo"
foo bar

--- revoke-show-regex-whole paged ---
// A regex revokes the rules for texts it can match as a whole.
#show "ab": set text(red)
#revoke regex("a|ab")
ab

--- revoke-show-label paged ---
#show <special>: set text(red)
#[A] <special>
#revoke <special>
#[B] <special>

--- revoke-show-condition paged ---
#show emph: set text(red)
#let plain = true
#revoke emph if plain
_default_
#[
  #revoke emph if not plain
]

--- revoke-not-selector eval ---
// Error: 9-10 expected symbol, string, label, function, regex, or selector, found integer
#revoke 1

--- revoke-shadowed-std eval ---
#let raw = 1
// Error: 9-12 expected symbol, string, label, function, regex, or selector, found integer
// Hint: 9-12 use `std.raw` to access the shadowed standard library function
#revoke raw

--- revoke-forbidden eval ---
// Error: 10-20 revoke is only allowed directly in code and content blocks
#let x = revoke raw

--- revoke-keyword-as-identifier eval ---
// Error: 6-12 expected pattern, found keyword `revoke`
// Hint: 6-12 keyword `revoke` is not allowed as an identifier; try `revoke_` instead
#let revoke = 1

--- revoke-missing-selector eval ---
// Error: 8 expected expression
#revoke

--- revoke-builtin-raw paged ---
// Revoking the built-in rules drops the monospace font.
`mono` \
#[
  #revoke raw with builtin
  `proportional`
]
`mono again`

--- revoke-builtin-heading paged ---
// The built-in size and weight of headings are gone, the numbering stays.
#set heading(numbering: "1.")
= Big
#[
  #revoke heading with builtin
  = Plain
]

--- revoke-builtin-in-show-rule paged ---
// Only the show rule's output is affected.
#show emph: it => {
  revoke raw with builtin
  `proportional`
}
`mono` _x_ `mono again`

--- revoke-builtin-not-element eval ---
// Error: 9-17 `with builtin` requires an element function or `where` selector
#revoke "string" with builtin

--- revoke-builtin-missing-keyword eval ---
// Error: 17 expected keyword `builtin`
#revoke raw with

--- revoke-rule-show paged ---
// Revoking a captured show rule leaves other rules for the same selector.
#let red = show strong: set text(red)
#show strong: it => underline(it)
#[
  #show: red
  *red and underlined*
  #[
    #revoke red
    *only underlined*
  ]
  *red and underlined*
]
*underlined*

--- revoke-rule-show-func paged ---
// A captured transformation.
#let box-it = show emph: it => box(stroke: 1pt, inset: 2pt, it)
#show: box-it
_boxed_
#revoke box-it
_plain_

--- revoke-rule-set paged ---
// A captured set rule is removed alone, other set rules for the field stay.
#set text(fill: blue)
#let green = set text(fill: green)
#[
  #show: green
  green
  #set text(size: 14pt)
  #revoke green
  blue but big
]

--- revoke-rule-before paged ---
// Rules applied after the revoke rule still apply.
#let r = show strong: set text(red)
#revoke r
#show: r
*red*

--- revoke-rule-regex paged ---
#let r = show "foo": "bar"
#show: r
foo
#revoke r
foo

--- revoke-rule-inactive paged ---
// Revoking a rule that is not active does nothing.
#let r = show strong: set text(red)
#revoke r
*default*

--- revoke-rule-compose paged ---
// A rule value works together with revoke and unset.
#let r = show heading: set text(red)
#show: r
#set heading(numbering: "1.")
= Red
#[
  #unset heading
  #revoke r
  = Plain
]

--- revoke-rule-in-show-rule paged ---
// Revoke a captured rule inside of matching elements.
#let r = show underline: set text(red)
#show: r
#show link: it => { revoke r; it }
#underline[red] and #link("https://typst.org")[#underline[default]]

--- revoke-rule-without-selector eval ---
// Error: 10-24 a show rule without a selector cannot be used as a value
// Hint: 10-24 write `show: ..` directly in the scope it should apply to
#let r = show: it => it

--- revoke-rule-builtin eval ---
#let r = show strong: set text(red)
// Error: 9-10 `with builtin` requires an element function or `where` selector
#revoke r with builtin

--- revoke-rule-typst-edition eval ---
// @edition typst
// Error: 10-23 set is only allowed directly in code and content blocks
#let r = set text(red)
