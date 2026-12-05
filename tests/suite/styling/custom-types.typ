// Test set rules and get rules on custom types.

--- custom-type-set paged empty ---
#let type callout(body, kind: "info" | "warning" = "info", size: length = 1pt)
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
#let type scaled(factor: float = 1.0)
#set scaled(factor: 2)
#context test(type(scaled.factor), float)

--- custom-type-set-hint-mismatch eval ---
#let type callout(body, kind: "info" | "warning" = "info")
// Error: 20-25 expected "info" or "warning"
#set callout(kind: "tip")

--- custom-type-set-required eval ---
#let type callout(body, kind = "info")
// Error: 14-23 cannot set required field `body` of callout
// Hint: 14-23 only fields with a default value can be set
#set callout(body: [A])

--- custom-type-set-unknown eval ---
#let type callout(body, kind = "info")
// Error: 14-23 unexpected argument: fill
#set callout(fill: red)

--- custom-type-set-positional eval ---
#let type callout(body, kind = "info")
// Error: 14-23 unexpected argument
#set callout("warning")

--- custom-type-set-other-type paged empty ---
// A set rule only affects the type it names.
#let type a(size = 1pt)
#let type b(size = 1pt)
#set a(size: 2pt)
#context test(a.size, 2pt)
#context test(b.size, 1pt)

--- custom-type-get-required-field paged empty ---
#let type point(x, y)
// Error: 16-17 type point does not contain field `x`
#context point.x

--- custom-type-get-without-context eval ---
#let type callout(body, kind = "info")
// Error: 10-14 can only be used when context is known
// Hint: 10-14 try wrapping this in a `context` expression
// Hint: 10-14 the `context` expression should wrap everything that depends on this function
#callout.kind

--- custom-type-set-show paged ---
// Set rules reach the fields in the default show rule.
#let type badge(body, fill: color = aqua) = {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}
#badge[A]
#set badge(fill: yellow)
#badge[B] #badge(fill: red)[C]

--- custom-type-set-if paged empty ---
#let type callout(body, kind = "info")
#set callout(kind: "warning") if false
#context test(callout.kind, "info")

--- custom-type-set-import paged empty ---
#import "../scripting/modules/types.typ": point, tagged
#set tagged(tag: "b")
#context test(tagged.tag, "b")
--- custom-type-set-fields paged empty ---
// An instance sees the fields set where it is placed.
#let type callout(body, kind = "info")
#set callout(kind: "warning")
#show callout: it => {
  test(it.kind, "warning")
  test(it.fields(), (body: [A], kind: "warning"))
}
#callout[A]

--- custom-type-selector eval ---
#let type callout(body, kind: "info" | "warning" = "info")
#test(repr(selector(callout)), "callout")
#test(repr(callout.where(kind: "warning")), "callout.where(kind: \"warning\")")
#test(callout.where(), selector(callout))
#test(selector(callout) == selector(heading), false)

--- custom-type-where-unknown-field eval ---
#let type callout(body, kind = "info")
// Error: 2-26 type `callout` does not have field `fill`
#callout.where(fill: red)

--- custom-type-where-from-body eval ---
// A binding in the body takes precedence over the methods of functions.
#let type callout(body) = {
  let where(..args) = "custom"
}
#test(callout.where(), "custom")

--- custom-type-with eval ---
#let type callout(body, kind = "info")
#let warning = callout.with(kind: "warning")
#test(warning[A], callout(kind: "warning")[A])

--- custom-type-show paged ---
// A show rule replaces the default show rule.
#let type badge(body, fill = aqua) = {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}
#badge[A]
#show badge: it => underline(it.body)
#badge[B]

--- custom-type-show-set paged ---
#let type callout(body, kind: "info" | "warning" = "info") = {
  show: it => block(stroke: 0.5pt, inset: 4pt, it.body)
}
#show callout.where(kind: "warning"): set text(red)
#callout[Info]
#callout(kind: "warning")[Warning]

--- custom-type-show-where-set-field paged ---
// `where` sees fields set with a set rule.
#let type callout(body, kind: "info" | "warning" = "info")
#show callout.where(kind: "warning"): it => text(red, it.body)
#show callout.where(kind: "info"): it => text(blue, it.body)
#callout[Info]
#set callout(kind: "warning")
#callout[Warning]

--- custom-type-show-default-display paged ---
// A show rule can wrap the default show rule.
#let type badge(body) = {
  show: it => box(fill: aqua, inset: 3pt, it.body)
}
#show badge: it => [(#it)]
#badge[A]

--- custom-type-show-distinct-types paged ---
// A show rule only applies to the type it names.
#let type a(body)
#let type b(body)
#show a: it => text(red, it.body)
#show b: it => text(blue, it.body)
#a[A] #b[B]

--- custom-type-show-nested paged ---
// Instances can contain instances of other types.
#let type item(body) = {
  show: it => [• #it.body]
}
#let type group(title, items: array) = {
  show: it => block[*#it.title* #for i in it.items [\ #i]]
}
#show item: set text(green)
#group([Fruit], (item[Apple], item[Pear]))

--- custom-type-show-set-own-field paged empty ---
// A show-set rule can set the fields of the type it selects.
#let type callout(body, kind = "info")
#show callout: set callout(kind: "warning")
#show callout: it => test(it.kind, "warning")
#callout[A]

--- custom-type-html html ---
// The default show rule applies to every target.
#let type badge(body) = {
  show: it => if target() == "html" { html.span(class: "badge", it.body) } else { it.body }
}
#let type point(x, y)
#badge[A] #point(1, 2)
