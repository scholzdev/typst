// Test enums defined with `let enum`.

--- enum-type-markup paged ---
#let enum art(info, warnung, fehler) = {
  let label(a) = match a {
    art.info => [Info],
    art.warnung => [Warnung],
    art.fehler => [Fehler],
  }
}

// A variant displays as its code representation.
#art.info, #art.fehler.label(), #art.warnung.name

--- enum-type-basics eval ---
#let enum art(info, warnung, fehler)
#test(repr(art), "art")
#test(repr(art.info), "art.info")
#test(type(art.info), art)
#test(type(art), type)
#test(art.info.name, "info")
#test(art.variants(), (art.info, art.warnung, art.fehler))
#test(art.info == art.info, true)
#test(art.info == art.fehler, false)
#test(art.info != art.warnung, true)
#test(art.info == "info", false)
#test(art.fehler in (art.info, art.fehler), true)
#test((art.info, art.fehler).map(a => a.name), ("info", "fehler"))

--- enum-type-is eval ---
#let enum art(info, warnung)
#test(art.info is art, true)
#test(art.info is art?, true)
#test(none is art?, true)
#test("info" is art, false)
#test(art.info is art.info, true)
#test(art.warnung is art.info, false)
#test(art.info is (str | art), true)

--- enum-type-identity eval ---
// Two definitions are different enums, even with the same name.
#let enum art(info)
#let first = art
#let enum art(info)
#test(first.info == art.info, false)
#test(first == art, false)
#test(first.info is art, false)

// Evaluating the same definition twice yields the same enum.
#let make() = {
  let enum level(low, high)
  level
}
#test(make() == make(), true)
#test(make().low == make().low, true)

--- enum-type-methods eval ---
#let enum art(info, warnung, fehler) = {
  let ernst(a) = a != art.info
  let standard = art.info
  let next(a) = match a {
    art.info => art.warnung,
    _ => art.fehler,
  }
}

#test(art.info.ernst(), false)
#test(art.fehler.ernst(), true)
#test(art.ernst(art.warnung), true)
#test(art.standard, art.info)
#test(art.info.next().next(), art.fehler)

--- enum-type-captures eval ---
#let threshold = 1
#let enum level(low, high) = {
  let weight(l) = if l == level.low { threshold } else { threshold + 1 }
}
#test(level.high.weight(), 2)

--- enum-type-unknown-variant eval ---
#let enum art(info, warnung, fehler)
// Error: 6-9 enum art does not have a variant `foo`
// Hint: 6-9 the variants of art are `info`, `warnung`, and `fehler`
#art.foo

--- enum-type-unknown-field eval ---
#let enum art(info)
// Error: 11-14 enum variant art.info does not have field `foo`
#art.info.foo

--- enum-type-no-method eval ---
#let enum art(info)
// Error: 2-15 type art has no method `nope`
#art.info.nope()

--- enum-type-constructor eval ---
#let enum art(info)
// Error: 2-5 enum art does not have a constructor
#art()

--- enum-type-variants-not-enum eval ---
// Error: 2-16 type integer is not an enum
#int.variants()

--- enum-type-hints eval ---
#let enum art(info, warnung, fehler)
#let severity(a is art) = a.name
#let maybe(a is art?: none) = a
#let either(a is art | str) = a
#let pick(n is int) -> art = if n == 0 { art.info } else { art.fehler }

#test(severity(art.warnung), "warnung")
#test(maybe(), none)
#test(maybe(a: art.info), art.info)
#test(either("x"), "x")
#test(either(art.fehler), art.fehler)
#test(pick(1), art.fehler)
#let x is art = art.info
#test(x, art.info)

--- enum-type-hint-mismatch eval ---
#let enum art(info)
#let severity(a is art) = a
// Error: 11-17 expected art, found string
#severity("info")

--- enum-type-hint-other-enum eval ---
#let enum art(info)
#let enum other(info)
#let severity(a is art) = a
// Error: 11-21 expected art, found other
#severity(other.info)

--- enum-type-match eval ---
#let enum art(info, warnung, fehler)
#let describe(a) = match a {
  art.info => "i",
  art.warnung | art.fehler => "w or f",
}
#test(describe(art.info), "i")
#test(describe(art.fehler), "w or f")

// A typed arm handles all variants.
#test(match art.fehler { a is art => a.name }, "fehler")

// Other values still yield `none`.
#test(describe(1), none)

--- enum-type-match-unhandled eval ---
#let enum art(info, warnung, fehler)
// Error: 8-18 no arm matches art.fehler
// Hint: 8-18 add arms for `art.warnung` and `art.fehler`, or a `_ => ..` arm
#match art.fehler {
  art.info => 1,
  art.warnung if false => 2,
}

--- enum-type-match-unhandled-single eval ---
#let enum art(info, warnung)
// Error: 8-19 no arm matches art.warnung
// Hint: 8-19 add an arm for `art.warnung`, or a `_ => ..` arm
#match art.warnung { art.info => 1 }

--- enum-type-if-let eval ---
#let enum art(info, warnung)
#let note(a) = if let art.info = a [Info] else [Other]
#test(note(art.info), [Info])
#test(note(art.warnung), [Other])

--- enum-type-module eval ---
#import "modules/types.typ"
#test(types.level.low is types.level, true)
#test(match types.level.high { types.level.low => 1, types.level.high => 2 }, 2)

--- enum-type-import-variants eval ---
#let enum art(info, warnung)
#import art: info, warnung
#test(info, art.info)
#test(warnung.name, "warnung")

--- enum-type-let-type-field paged ---
#let enum art(info, warnung, fehler)
#let type meldung(body, art is art: art.info) = {
  show: it => [#it.art.name: #it.body]
}

#meldung[A] \
#set meldung(art: art.fehler)
#meldung[B] \
#[
  #unset meldung(art)
  #meldung[C] \
]
#show meldung.where(art: art.fehler): set text(red)
#meldung[D] \
#meldung(art: art.warnung)[E]

--- enum-type-let-type-field-context paged empty ---
#let enum art(info, fehler)
#let type meldung(body, art is art: art.info)
#context test(meldung.art, art.info)
#set meldung(art: art.fehler)
#context test(meldung.art, art.fehler)
#unset meldung(art)
#context test(meldung.art, art.info)

--- enum-type-let-type-field-mismatch eval ---
#let enum art(info)
#let type meldung(body, art is art: art.info)
// Error: 19-25 expected art, found string
#set meldung(art: "info")

--- enum-type-list-element paged ---
// The list element `enum` still works.
#enum[First][Second]
#enum(start: 3, enum.item[Third])

--- enum-type-keyword-contextual eval ---
// `enum` is only a keyword directly before a name.
#let enum = 5
#test(enum, 5)

#let enum(x) = x + 1
#test(enum(1), 2)

#let f(enum) = enum
#test(f(3), 3)

--- enum-type-payload-variant eval ---
// Error: 24-35 enum variants with fields are not supported yet
// Hint: 24-35 write the variant without parentheses: `rect`
#let enum form(circle, rect(width))

--- enum-type-empty eval ---
// Error: 16-20 an enum must have at least one variant
#let enum none_(  )

--- enum-type-missing-variants eval ---
// Error: 14 expected variants
#let enum art

--- enum-type-duplicate-variant eval ---
// Error: 21-25 duplicate variant: info
#let enum art(info, info)

--- enum-type-invalid-variant eval ---
// Error: 15-17 unexpected integer
#let enum art(12, info)

--- enum-type-body-not-block eval ---
// Error: 22 expected code block
// Error: 22 expected semicolon or line break
#let enum art(info) = 1

--- enum-type-body-show eval ---
// Error: 25-39 an enum cannot have a default show rule yet
#let enum art(info) = { show: it => it }

--- enum-type-body-variant-name eval ---
// Error: 29-33 a binding in the body of an enum cannot have the name of a variant
// Hint: 29-33 info is a variant of art
#let enum art(info) = { let info = 1 }

--- enum-type-body-expression eval ---
// Error: 25-26 the body of an enum can only define bindings
// Hint: 25-26 this expression produces a value of type integer
#let enum art(info) = { 1 }
