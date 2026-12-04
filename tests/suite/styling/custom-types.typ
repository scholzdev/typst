// Test set rules and get rules on custom types.

--- custom-type-set paged empty ---
#let type callout(body, kind is "info" | "warning": "info", size is length: 1pt)
#set callout(kind: "warning")
#context test(callout.kind, "warning")
#context test(callout.size, 1pt)
#[
  #set callout(size: 2pt)
  #context test(callout.size, 2pt)
  #context test(callout.kind, "warning")
]
#context test(callout.size, 1pt)

--- custom-type-set-cast paged empty ---
#let type scaled(factor is float: 1.0)
#set scaled(factor: 2)
#context test(type(scaled.factor), float)

--- custom-type-set-hint-mismatch eval ---
#let type callout(body, kind is "info" | "warning": "info")
// Error: 20-25 expected "info" or "warning"
#set callout(kind: "tip")

--- custom-type-set-required eval ---
#let type callout(body, kind: "info")
// Error: 14-23 unexpected argument: body
#set callout(body: [A])

--- custom-type-set-unknown eval ---
#let type callout(body, kind: "info")
// Error: 14-23 unexpected argument: fill
#set callout(fill: red)

--- custom-type-set-positional eval ---
#let type callout(body, kind: "info")
// Error: 14-23 unexpected argument
#set callout("warning")

--- custom-type-set-other-type paged empty ---
// A set rule only affects the type it names.
#let type a(size: 1pt)
#let type b(size: 1pt)
#set a(size: 2pt)
#context test(a.size, 2pt)
#context test(b.size, 1pt)

--- custom-type-get-required-field paged empty ---
#let type point(x, y)
// Error: 16-17 type point does not contain field `x`
#context point.x

--- custom-type-get-without-context eval ---
#let type callout(body, kind: "info")
// Error: 10-14 can only be used when context is known
// Hint: 10-14 try wrapping this in a `context` expression
// Hint: 10-14 the `context` expression should wrap everything that depends on this function
#callout.kind

--- custom-type-set-show paged ---
// Set rules reach the fields in the default show rule.
#let type badge(body, fill is color: aqua) = {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}
#badge[A]
#set badge(fill: yellow)
#badge[B] #badge(fill: red)[C]

--- custom-type-set-if paged empty ---
#let type callout(body, kind: "info")
#set callout(kind: "warning") if false
#context test(callout.kind, "info")

--- custom-type-set-import paged empty ---
#import "../scripting/modules/types.typ": point, tagged
#set tagged(tag: "b")
#context test(tagged.tag, "b")
