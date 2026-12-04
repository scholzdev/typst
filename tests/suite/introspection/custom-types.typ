// Test introspection of custom types.

--- custom-type-query paged ---
#let type callout(body, kind is "info" | "warning": "info")
#callout[A]
#callout(kind: "warning")[B]
#set callout(kind: "warning")
#callout[C]
#context {
  test(query(callout).len(), 3)
  test(query(callout.where(kind: "warning")).map(it => it.body), ([B], [C]))
  test(query(callout).first().kind, "info")
}

--- custom-type-query-distinct-types paged ---
#let type a(body)
#let type b(body)
#a[1] #b[2] #a[3]
#context test(query(a).map(it => it.body), ([1], [3]))

--- custom-type-label paged ---
#let type point(x, y)
#point(1, 2) <origin>
#context {
  let p = query(<origin>).first()
  test(p is point, true)
  test(p.x, 1)
  test(p.label, <origin>)
}

--- custom-type-location paged ---
#let type marker(name) = {
  show: it => [#it.name is on page #it.location().page()]
}
#marker("A")
#pagebreak()
#marker("B")

--- custom-type-counter paged ---
// A counter for a custom type counts its instances.
#let type exercise(body) = {
  show: it => block[*Exercise #context counter(exercise).display()* #it.body]
}
#exercise[Add.]
#exercise[Multiply.]
#context test(counter(exercise).final(), (2,))

--- custom-type-before-after paged ---
#let type note(body)
#note[A]
#context test(query(selector(note).before(here())).len(), 1)
#note[B]
#context test(query(selector(note).after(here())).len(), 0)
