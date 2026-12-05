// Test unset rules.

--- unset paged empty ---
#set text(size: 20pt)
#set heading(numbering: "1.")
#context test(text.size, 20pt)
#{
  unset text
  context test(text.size, 11pt)
  context test(heading.numbering, "1.")
  set text(size: 14pt)
  context test(text.size, 14pt)
}
#context test(text.size, 20pt)

--- unset-fold paged empty ---
// Folded properties start over from their default value.
#set rect(stroke: red)
#set rect(stroke: 2pt)
#context test(rect.stroke, 2pt + red)
#{
  unset rect
  context test(rect.stroke, auto)
  set rect(stroke: 3pt)
  context test(rect.stroke, stroke(3pt))
}

--- unset-fields paged empty ---
// Only the given fields fall back to their defaults.
#set text(fill: red, size: 20pt, weight: "bold")
#unset text(fill, size)
#context test(text.fill, luma(0%))
#context test(text.size, 11pt)
#context test(text.weight, "bold")

--- unset-fields-fold paged empty ---
#set rect(stroke: red, fill: blue)
#set rect(stroke: 2pt)
#unset rect(stroke)
#context test(rect.stroke, auto)
#context test(rect.fill, blue)
#set rect(stroke: 3pt)
#context test(rect.stroke, stroke(3pt))

--- unset-fields-later-set-rules paged empty ---
// Set rules after an unset rule apply again, also to unset fields.
#set text(fill: red, size: 20pt)
#unset text(fill)
#set text(fill: blue)
#context test(text.fill, blue)
#context test(text.size, 20pt)
#unset text(size)
#context test(text.fill, blue)
#context test(text.size, 11pt)
#set text(size: 14pt)
#unset text(fill)
#context test(text.fill, luma(0%))
#context test(text.size, 14pt)

--- unset-fields-and-all paged empty ---
// Unsetting a field after unsetting everything changes nothing, and unsetting
// everything also unsets the fields set after a field-level unset rule.
#set text(fill: red, size: 20pt)
#unset text(fill)
#set text(fill: blue)
#unset text
#context test(text.fill, luma(0%))
#context test(text.size, 11pt)

--- unset-fields-other-element paged empty ---
// Unsetting the fields of one element does not affect another.
#set text(fill: red)
#set rect(fill: red)
#unset rect(fill)
#context test(text.fill, red)
#context test(rect.fill, none)

--- unset-nested paged empty ---
// Unset rules apply to the rest of their scope, also to nested scopes.
#set text(fill: red, size: 20pt)
#[
  #unset text(fill)
  #context test(text.fill, luma(0%))
  #[
    #context test(text.fill, luma(0%))
    #set text(fill: blue)
    #context test(text.fill, blue)
  ]
  #context test(text.fill, luma(0%))
  #context test(text.size, 20pt)
]
#context test(text.fill, red)

--- unset-condition paged empty ---
#set text(size: 20pt, fill: red)
#{
  unset text(fill) if false
  context test(text.fill, red)
  unset text(fill) if true
  context test(text.fill, luma(0%))
  unset text if false
  context test(text.size, 20pt)
  unset text if true
  context test(text.size, 11pt)
}

--- unset-path paged empty ---
// The element can be given as a path.
#set math.equation(numbering: "(1)")
#unset math.equation(numbering)
#context test(math.equation.numbering, none)
#set text(fill: red)
#unset std.text(fill)
#context test(text.fill, luma(0%))

--- unset-show-set paged ---
// Show-set rules are unset, too, but only the given element's properties.
#show heading: set heading(numbering: "1.")
#show heading: set text(red)
= Numbered and red
#unset heading
= Red
#show heading: set heading(numbering: "(a)")
= Numbered again

--- unset-show-set-text paged ---
// Built-in show-set rules stay.
#show heading: set text(red)
#unset text
= Bold

--- unset-in-show-set-rule paged ---
// An unset rule in a show-set rule keeps the built-in show-set styles.
#set text(fill: blue)
#show heading: unset text
#show raw: unset text
#show heading: set text(style: "italic")
= Bold and italic
`monospace`

--- unset-fields-in-show-set-rule paged empty ---
// Headings are placed so that the page stays empty.
#set text(fill: red, size: 8pt)
#show heading.where(level: 1): unset text(fill)
#show heading.where(level: 2): unset text(size)
#place[= #context {
  test(text.fill, luma(0%))
  test(text.size < 12pt, true)
}]
#place[== #context {
  test(text.fill, red)
  test(text.size > 13pt, true)
}]
#context test(text.fill, red)

--- unset-fields-in-show-set-rule-later-rules paged empty ---
// Rules defined after the show-set rule still apply to the element.
#set text(fill: red)
#show heading: unset text(fill)
#place[= #context test(text.fill, luma(0%))]
#show heading: set text(fill: blue)
#place[= #context test(text.fill, blue)]

--- unset-fields-in-show-set-rule-same-element paged empty ---
// An unset rule in a show-set rule also unsets fields of the element itself.
#let number(..nums) = none
#set heading(numbering: number, supplement: [Chapter])
#show heading.where(level: 2): unset heading(numbering)
#place[= #context test(heading.numbering, number)]
#place[== #context {
  test(heading.numbering, none)
  test(heading.supplement, [Chapter])
}]

--- unset-page paged ---
#set page(width: 80pt, height: 40pt, fill: aqua)
On aqua
#unset page
#set page(width: 80pt, height: 40pt)
Default fill

--- unset-custom-type paged empty ---
#let type note(body, kind is str: "info", size is length: 1pt)
#set note(kind: "error", size: 2pt)
#context test(note.kind, "error")
#{
  unset note
  context test(note.kind, "info")
  context test(note.size, 1pt)
  set note(size: 3pt)
  context test(note.size, 3pt)
}
#context test(note.kind, "error")

--- unset-custom-type-fields paged empty ---
// Only the given fields fall back to their defaults, and set rules after the
// unset rule apply again.
#let type note(body, kind is str: "info", size is length: 1pt)
#set note(kind: "error", size: 2pt)
#unset note(kind)
#context test(note.kind, "info")
#context test(note.size, 2pt)
#set note(kind: "warning")
#context test(note.kind, "warning")
#unset note(size)
#context test(note.kind, "warning")
#context test(note.size, 1pt)

--- unset-custom-type-fields-and-all paged empty ---
#let type note(body, kind is str: "info", size is length: 1pt)
#set note(kind: "error", size: 2pt)
#unset note(kind)
#set note(kind: "warning")
#unset note
#context test(note.kind, "info")
#context test(note.size, 1pt)

--- unset-custom-type-other paged empty ---
// Unsetting one custom type affects neither other custom types, even with a
// field of the same name, nor elements, and the other way around.
#let type note(kind is str: "info")
#let type badge(kind is str: "plain")
#set note(kind: "error")
#set badge(kind: "loud")
#set text(fill: red)
#unset note
#context test(note.kind, "info")
#context test(badge.kind, "loud")
#context test(text.fill, red)
#set note(kind: "error")
#unset badge(kind)
#unset text
#context test(note.kind, "error")
#context test(badge.kind, "plain")

--- unset-custom-type-nested paged empty ---
#let type note(kind is str: "info", size is length: 1pt)
#set note(kind: "error", size: 2pt)
#[
  #unset note(kind)
  #context test(note.kind, "info")
  #[
    #context test(note.kind, "info")
    #set note(kind: "warning")
    #context test(note.kind, "warning")
  ]
  #context test(note.kind, "info")
  #context test(note.size, 2pt)
]
#context test(note.kind, "error")

--- unset-custom-type-condition paged empty ---
#let type note(kind is str: "info", size is length: 1pt)
#set note(kind: "error", size: 2pt)
#{
  unset note(kind) if false
  context test(note.kind, "error")
  unset note(kind) if true
  context test(note.kind, "info")
  unset note if false
  context test(note.size, 2pt)
  unset note if true
  context test(note.size, 1pt)
}

--- unset-custom-type-path paged empty ---
#import "../scripting/modules/types.typ"
#set types.tagged(tag: "b")
#unset types.tagged(tag)
#context test(types.tagged.tag, "a")

--- unset-custom-type-instance paged empty ---
// Instances see the reset values in their default show rule and fields.
#let type note(expected, kind is str: "info", size is length: 1pt) = {
  show: it => test((it.kind, it.size), it.expected)
}
#set note(kind: "error", size: 2pt)
#note(("error", 2pt))
#unset note(kind)
#note(("info", 2pt))
#unset note
#note(("info", 1pt))
#show note: it => test(it.fields(), (expected: none, kind: "info", size: 1pt))
#note(none)

--- unset-custom-type-show-set paged empty ---
// Show-set rules are unset, too, but only the custom type's properties.
// Headings are placed so that the page stays empty.
#let type note(kind is str: "info")
#let type badge(kind is str: "plain")
#show heading: set note(kind: "heading")
#show heading: set badge(kind: "heading")
#show heading: set text(fill: red)
#place[= #context test(note.kind, "heading")]
#unset note
#place[= #context {
  test(note.kind, "info")
  test(badge.kind, "heading")
  test(text.fill, red)
}]
#show heading: set note(kind: "again")
#place[= #context test(note.kind, "again")]

--- unset-custom-type-in-show-set-rule paged empty ---
// An unset rule in a show-set rule unsets the fields of the matched instances
// and of their content, while rules defined after it still apply.
#let type note(expected, kind is str: "info", size is length: 1pt) = {
  show: it => test((it.kind, it.size), it.expected)
}
#set note(kind: "error", size: 2pt)
#show note.where(expected: ("info", 2pt)): unset note(kind)
#note(("info", 2pt))
#note(("error", 2pt))
#show heading: unset note
#place[= #note(("info", 1pt))]
#show note: set note(kind: "warning")
#note(("warning", 2pt))

--- unset-identifier eval ---
// `unset` stays usable as an identifier.
#let unset = 1
#test(unset, 1)
#test(unset + 1, 2)
#let unset(x) = x + 1
#test(unset(1), 2)
#let unset(body) = body
#test(unset[A], [A])
#let r = {
  let unset = "a"
  let text = "b"
  unset
  text
}
#test(r, "ab")
#let (unset, other) = (1, 2)
#test(unset, 1)
#test((unset: 3).unset, 3)
#for unset in (4,) { test(unset, 4) }

--- unset-identifier-markup paged ---
// In markup, `unset` starts an unset rule only if an identifier follows on
// the same line.
#let unset = [U]
#unset, #unset.text #unset
text

--- unset-not-element eval ---
// Error: 8-16 only element functions can be used in unset rules
#unset calc.abs

--- unset-not-func eval ---
#let one = 1
// Error: 8-11 expected function, found integer
#unset one

--- unset-custom-type-unknown-field eval ---
#let type note(body, kind: "info")
// Error: 13-17 type `note` does not have field `size`
#unset note(size)

--- unset-custom-type-required-field eval ---
#let type note(body, kind: "info")
// Error: 13-17 cannot unset `body` of `note`
// Hint: 13-17 only fields that set rules can change can be unset
#unset note(body)

--- unset-custom-type-no-fields eval ---
#let type note(body, kind: "info")
// Error: 12-14 expected at least one field
// Hint: 12-14 use `unset note` to unset all fields
#unset note()

--- unset-custom-type-where eval ---
#let type note(body, kind: "info")
// Error: 8-18 cannot unset fields for only some elements
// Hint: 8-18 unset rules apply to all `note` elements
// Hint: 8-18 use a show-set rule instead: `show note.where(..): unset note`
#unset note.where(kind: "info")

--- unset-shadowed-std eval ---
#let raw = 1
// Error: 8-11 expected function, found integer
// Hint: 8-11 use `std.raw` to access the shadowed standard library function
#unset raw

--- unset-where eval ---
// Error: 8-21 cannot unset fields for only some elements
// Hint: 8-21 unset rules apply to all `heading` elements
// Hint: 8-21 use a show-set rule instead: `show heading.where(..): unset heading`
#unset heading.where(level: 1)

--- unset-unknown-field eval ---
// Error: 13-19 element `text` does not have field `colour`
#unset text(colour)

--- unset-required-field eval ---
// Error: 16-20 cannot unset `body` of `heading`
// Hint: 16-20 only fields that set rules can change can be unset
#unset heading(body)

--- unset-shorthand-field eval ---
// Error: 14-21 cannot unset `spacing` of `block`
// Hint: 14-21 `spacing` is a shorthand for other fields, unset those instead
#unset block(spacing)

--- unset-named-field eval ---
// Error: 13-22 expected field name, found named argument
// Hint: 13-22 to change the value of `fill`, use a set rule
#unset text(fill: red)

--- unset-field-not-ident eval ---
// Error: 13-19 expected field name
#unset text("fill")

--- unset-no-fields eval ---
// Error: 12-14 expected at least one field
// Hint: 12-14 use `unset text` to unset all fields
#unset text()

--- unset-condition-not-bool eval ---
// Error: 16-17 expected boolean, found integer
#unset text if 1

--- unset-forbidden eval ---
// Error: 10-20 unset is only allowed directly in code and content blocks
#let x = unset text

--- unset-trailing-content eval ---
// Error: 12 expected semicolon or line break
#unset text more

--- unset-unknown-variable eval ---
// In markup, `#unset` followed by something other than an identifier is an
// identifier.
// Error: 2-7 unknown variable `unset`
#unset 1
