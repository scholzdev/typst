// Test revoke rules.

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

--- revoke-set paged empty ---
#set text(size: 20pt)
#set heading(numbering: "1.")
#context test(text.size, 20pt)
#{
  revoke set text
  context test(text.size, 11pt)
  context test(heading.numbering, "1.")
  set text(size: 14pt)
  context test(text.size, 14pt)
}
#context test(text.size, 20pt)

--- revoke-set-fold paged empty ---
// Folded properties start over from their default value.
#set rect(stroke: red)
#set rect(stroke: 2pt)
#context test(rect.stroke, 2pt + red)
#{
  revoke set rect
  context test(rect.stroke, auto)
  set rect(stroke: 3pt)
  context test(rect.stroke, stroke(3pt))
}

--- revoke-set-show-set paged ---
// Show-set rules are revoked, too, but only the given element's properties.
#show heading: set heading(numbering: "1.")
#show heading: set text(red)
= Numbered and red
#revoke set heading
= Red
#show heading: set heading(numbering: "(a)")
= Numbered again

--- revoke-set-show-set-text paged ---
// Built-in show-set rules stay.
#show heading: set text(red)
#revoke set text
= Bold

--- revoke-set-in-show-set-rule paged ---
// A revoke set rule in a show-set rule keeps the built-in show-set styles.
#set text(fill: blue)
#show heading: revoke set text
#show raw: revoke set text
#show heading: set text(style: "italic")
= Bold and italic
`monospace`

--- revoke-set-condition paged empty ---
#set text(size: 20pt)
#{
  revoke set text if false
  context test(text.size, 20pt)
  revoke set text if true
  context test(text.size, 11pt)
}

--- revoke-set-page paged ---
#set page(width: 80pt, height: 40pt, fill: aqua)
On aqua
#revoke set page
#set page(width: 80pt, height: 40pt)
Default fill

--- revoke-set-where eval ---
// Error: 13-36 cannot revoke set rules for only some elements
// Hint: 13-36 set rules apply to the properties of all `heading` elements
// Hint: 13-36 use `revoke` without `set` to revoke show rules for some elements
#revoke set heading.where(level: 1)

--- revoke-set-not-element eval ---
// Error: 13-21 only element functions can be used in `revoke set` rules
#revoke set calc.abs

--- revoke-set-not-func eval ---
// Error: 13-14 expected function, found integer
#revoke set 1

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
