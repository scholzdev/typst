// Test enum variants with fields.

--- enum-payload-markup paged ---
#let enum form(kreis(r is length), rechteck(b is length, h is length: 1cm), leer) = {
  let flaeche(f) = match f {
    form.kreis(r) => calc.round(calc.pi * r / 1pt * r / 1pt),
    form.rechteck(b, h) => calc.round(b / 1pt * h / 1pt),
    form.leer => 0,
  }
  show: it => box(stroke: 0.5pt, inset: 2pt)[#it.func(): #it.flaeche()]
}

// The enum's default show rule applies to all variants with fields.
#form.kreis(2pt) #form.rechteck(3pt, h: 2pt) #form.leer

// Set rules affect fields with defaults, and show rules can select a variant,
// a variant with certain fields, or all variants with fields.
#set form.rechteck(h: 1pt)
#form.rechteck(3pt)

#show form.kreis.where(r: 2pt): [two]
#form.kreis(2pt) #form.kreis(3pt)

#show form: it => [any #repr(it)]
#form.kreis(2pt) #form.rechteck(3pt) #form.leer

--- enum-payload-basics eval ---
#let enum form(kreis(r is length), rechteck(b is length, h is length: 1cm), leer)
#let k = form.kreis(2pt)
#test(repr(k), "form.kreis(r: 2pt)")
#test(repr(form.rechteck(3pt, h: 2pt)), "form.rechteck(b: 3pt, h: 2pt)")
#test(repr(form.kreis), "form.kreis")
#test(k.r, 2pt)
#test(type(k), form)
#test(type(form.kreis), type)
#test(k.func(), form.kreis)
#test(form.variants(), (form.kreis, form.rechteck, form.leer))
#test(k == form.kreis(2pt), true)
#test(k == form.kreis(3pt), false)
#test(k == form.rechteck(2pt, h: 2pt), false)
#test(k != form.leer, true)
#test(form.leer == form.leer, true)
#test(k.has("r"), true)
#test(form.rechteck(3pt).has("h"), false)
#test(k.fields(), (r: 2pt))

--- enum-payload-is eval ---
#let enum form(kreis(r), rechteck(b, h: 1cm), leer)
#let k = form.kreis(2pt)
#test(k is form, true)
#test(k is form.kreis, true)
#test(k is form.rechteck, false)
#test(k is content, true)
#test(form.leer is form, true)
#test(form.leer is form.kreis, false)
#test(k is form.rechteck | form.kreis, true)

// Parameters can expect the enum or a variant.
#let radius(k is form.kreis) = k.r
#test(radius(k), 2pt)
#let name(f is form) = repr(f.func())
#test(name(form.rechteck(1pt)), "form.rechteck")

--- enum-payload-hint-mismatch eval ---
#let enum form(kreis(r), rechteck(b))
#let radius(k is form.kreis) = k.r
// Error: 9-27 expected form.kreis, found form
#radius(form.rechteck(1pt))

--- enum-payload-identity eval ---
#let make() = {
  let enum form(kreis(r))
  form
}
#test(make(), make())
#test(make().kreis(1pt), make().kreis(1pt))

--- enum-payload-construct-errors eval ---
#let enum form(kreis(r is length), rechteck(b is length, h is length: 1cm))
// Error: 13-16 expected length, found string
#form.kreis("a")

--- enum-payload-construct-missing eval ---
#let enum form(kreis(r is length))
// Error: 2-14 missing argument: r
#form.kreis()

--- enum-payload-construct-unknown eval ---
#let enum form(rechteck(b, h: 1cm))
// Error: 21-27 unexpected argument: d
#form.rechteck(1pt, d: 2pt)

--- enum-payload-methods eval ---
#let enum form(kreis(r), quadrat(a), leer) = {
  let groesse(f) = match f {
    form.kreis(r) => r * 2,
    form.quadrat(a) => a,
    form.leer => 0pt,
  }
}
#test(form.kreis(2pt).groesse(), 4pt)
#test(form.quadrat(3pt).groesse(), 3pt)
#test(form.leer.groesse(), 0pt)

--- enum-payload-match eval ---
#let enum form(kreis(r), rechteck(b, h: 1cm), leer)
#let r = form.rechteck(3pt, h: 2pt)

// Positional patterns follow the order of the fields.
#test(match r { form.rechteck(b, h) => (b, h) }, (3pt, 2pt))

// Named patterns pick fields by name, and `..` ignores the rest.
#test(match r { form.rechteck(h: x, ..) => x }, 2pt)
#test(match r { form.rechteck(b, ..) => b }, 3pt)
#test(match r { form.rechteck(_, h) => h }, 2pt)

// A named sink collects the remaining fields.
#test(match r { form.rechteck(b, ..rest) => rest }, (h: 2pt))

// Nested patterns must match, too.
#let describe(f) = match f {
  form.kreis(0pt) => "dot",
  form.kreis(r is length) => "circle",
  form.kreis(_) => "odd circle",
  form.rechteck(b, h) if b == h => "square",
  form.rechteck(..) => "rectangle",
  form.leer => "empty",
}
#test(describe(form.kreis(0pt)), "dot")
#test(describe(form.kreis(1pt)), "circle")
#test(describe(form.kreis("x")), "odd circle")
#test(describe(form.rechteck(1pt, h: 1pt)), "square")
#test(describe(form.rechteck(1pt, h: 2pt)), "rectangle")

// A placeholder does not read its field, so the field need not be known.
#test(match form.rechteck(1pt) { form.rechteck(b, _) => b }, 1pt)
#test(describe(form.leer), "empty")

// Alternatives can destructure different variants.
#test(match r { form.kreis(x) | form.rechteck(x, ..) => x }, 3pt)

// Other values do not match, and the match yields `none`.
#test(match 1 { form.kreis(r) => r }, none)
#test(match [a] { form.kreis(r) => r }, none)

--- enum-payload-match-context paged empty ---
#let enum form(rechteck(b, h: 1cm))
#set form.rechteck(h: 2pt)

// A field without a value comes from the set rules in context.
#context test(match form.rechteck(1pt) { form.rechteck(b, h) => h }, 2pt)

--- enum-payload-match-unknown-field eval ---
#let enum form(rechteck(b, h: 1cm))
// Error: 46-47 field "h" in form.rechteck is not known at this point
// Hint: 46-47 match within `context` to read the field from set rules
#match form.rechteck(1pt) { form.rechteck(b, h) => h }

--- enum-payload-match-too-many eval ---
#let enum form(kreis(r))
// Error: 36-42 too many fields to destructure
// Hint: 36-42 form.kreis has 1 field, but the pattern destructures 2
#match form.kreis(1pt) { form.kreis(a, b) => a }

--- enum-payload-match-not-enough eval ---
#let enum form(rechteck(b, h: 1cm))
// Error: 42-45 not enough fields to destructure
// Hint: 42-45 the pattern leaves out `h` of form.rechteck
// Hint: 42-45 add `..` to ignore the remaining fields
#match form.rechteck(1pt) { form.rechteck(b) => b }

--- enum-payload-match-unknown-name eval ---
#let enum form(kreis(r))
// Error: 37-38 form.kreis does not have field `d`
// Hint: 37-38 the fields of form.kreis are `r`
#match form.kreis(1pt) { form.kreis(d: x) => x }

--- enum-payload-match-twice eval ---
#let enum form(kreis(r))
// Error: 40-44 this field is already destructured
#match form.kreis(1pt) { form.kreis(a, r: b) => a }

--- enum-payload-match-unit-variant eval ---
#let enum form(kreis(r), leer)
// Error: 20-29 form.leer has no fields
// Hint: 20-29 match it without parentheses: `form.leer`
#match form.leer { form.leer() => 0 }

--- enum-payload-match-enum eval ---
#let enum form(kreis(r))
// Error: 26-30 enum form has no fields
// Hint: 26-30 destructure one of its variants with fields instead
#match form.kreis(1pt) { form(r) => r }

--- enum-payload-match-not-type eval ---
#let f(x) = x
// Error: 12-13 expected a type with fields, found function
// Hint: 12-13 only instances of types defined with `let type` and of enum variants with fields can be destructured like this
#match 1 { f(x) => x }

--- enum-payload-match-unknown-path eval ---
// Error: 12-13 unknown variable `x`
#match 1 { x.y() => 2 }

--- enum-payload-match-unhandled eval ---
#let enum form(kreis(r), rechteck(b, h: 1cm), leer)
// Error: 8-26 no arm matches form.rechteck(b: 1pt)
// Hint: 8-26 add arms for `form.rechteck(..)` and `form.leer`, or a `_ => ..` arm
#match form.rechteck(1pt) {
  form.kreis(r) => r,
  form.rechteck(0pt, h) => h,
}

--- enum-payload-match-unhandled-covered eval ---
#let enum form(kreis(r), rechteck(b), leer)
// A destructuring arm whose patterns match anything handles its variant, and
// so does a typed arm.
// Error: 8-17 no arm matches form.leer
// Hint: 8-17 add an arm for `form.leer`, or a `_ => ..` arm
#match form.leer {
  form.kreis(_) => 1,
  r is form.rechteck => 2,
}

--- enum-payload-if-let eval ---
#let enum form(kreis(r), leer)
#let radius(f) = if let form.kreis(r) = f { r } else { none }
#test(radius(form.kreis(2pt)), 2pt)
#test(radius(form.leer), none)

#let shapes = (form.kreis(1pt), form.kreis(2pt), form.leer, form.kreis(3pt))
#let sum = 0pt
#let i = 0
#while let form.kreis(r) = shapes.at(i) {
  sum += r
  i += 1
}
#test(sum, 3pt)

--- enum-payload-let-type eval ---
// Instances of types defined with `let type` can be destructured, too.
#let type point(x, y: 0pt)
#test(match point(1pt, y: 2pt) { point(x, y) => x + y }, 3pt)
#test(match point(1pt, y: 2pt) { point(y: b, ..) => b }, 2pt)

--- enum-payload-captures eval ---
#let (radius, k) = {
  let enum form(kreis(r))
  (f => match f { form.kreis(r) => r }, form.kreis(4pt))
}
#test(radius(k), 4pt)

--- enum-payload-mixed eval ---
#let enum ampel(rot, gelb, gruen, blinkend(farbe)) = {
  let aktiv(a) = a != ampel.rot
}
#test(ampel.rot.aktiv(), false)
#test(ampel.blinkend(ampel.gelb).aktiv(), true)
#test(ampel.blinkend(ampel.gelb).farbe, ampel.gelb)
#test(repr(ampel.blinkend(ampel.gelb)), "ampel.blinkend(farbe: ampel.gelb)")
#test(match ampel.blinkend(ampel.gelb) { ampel.blinkend(ampel.gelb) => true }, true)

--- enum-payload-set-unset paged ---
#let enum form(rechteck(b, h: 4pt)) = {
  show: it => box(width: it.b, height: it.h, fill: blue)
}
#form.rechteck(10pt)
#set form.rechteck(h: 8pt)
#form.rechteck(10pt)
#[
  #unset form.rechteck(h)
  #form.rechteck(10pt)
]
#[
  #unset form.rechteck
  #form.rechteck(10pt)
]
#form.rechteck(10pt)

--- enum-payload-revoke paged ---
#let enum form(kreis(r)) = { show: it => [circle] }
#show form: [any]
#form.kreis(1pt)
#revoke form
#form.kreis(1pt)

--- enum-payload-set-required eval ---
#let enum form(kreis(r))
// Error: 17-23 cannot set required field `r` of form.kreis
// Hint: 17-23 only fields with a default value can be set
#set form.kreis(r: 1pt)

--- enum-payload-set-enum eval ---
#let enum form(kreis(r: 1pt), leer)
// Error: 6-10 enums cannot be used in set rules
// Hint: 6-10 set the fields of a variant instead, like `set form.kreis(..)`
#set form(r: 2pt)

--- enum-payload-unset-enum eval ---
#let enum form(kreis(r: 1pt), leer)
// Error: 8-12 enums cannot be used in unset rules
// Hint: 8-12 unset the fields of a variant instead, like `unset form.kreis(..)`
#unset form

--- enum-payload-where-enum eval ---
#let enum form(kreis(r: 1pt), leer)
// Error: 12-17 enum form does not have a variant `where`
// Hint: 12-17 to select the instances of a variant with certain fields, call `where` on the variant, like `form.kreis.where(..)`
#show form.where(r: 1pt): none

--- enum-payload-show-unit-enum eval ---
#let enum art(info, warnung)
// Error: 7-10 enum art has no variants with fields
// Hint: 7-10 only the instances of variants with fields are content
#show art: none

--- enum-payload-query paged ---
#let enum form(kreis(r), leer) = { show: it => [(#it.r)] }
#form.kreis(1pt) #form.kreis(2pt)
#context query(form).map(k => k.r).sum()

--- enum-payload-empty-fields eval ---
// Error: 21-23 a variant with fields must have at least one field
// Hint: 21-23 write the variant without parentheses: `kreis`
#let enum form(kreis())

--- enum-payload-sink-field eval ---
// Error: 22-25 a type cannot have an argument sink
#let enum form(kreis(..r))

--- enum-payload-body-field-name eval ---
// Error: 34-35 a binding in the body of an enum cannot have the name of a field
// Hint: 34-35 r is a field of form.kreis
#let enum form(kreis(r)) = { let r = 1 }

--- enum-payload-body-two-shows eval ---
// Error: 46-60 an enum can only have one default show rule
#let enum form(kreis(r)) = { show: it => it; show: it => it }
