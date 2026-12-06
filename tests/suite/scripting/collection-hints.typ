// Test typed collections in type hints: `array<T>` and `dictionary<V>`.

--- collection-hint-param eval ---
#let total(xs: array<int>) = xs.sum(default: 0)
#test(total(xs: (1, 2, 3)), 6)
#test(total(xs: ()), 0)

--- collection-hint-param-element-error eval ---
#let f(members: array<str>) = members
// Error: 13-21 expected array<str>, found array containing integer at index 1
#f(members: ("a", 1))

--- collection-hint-not-array eval ---
#let f(members: array<str>) = members
// Error: 13-16 expected array<str>, found string
#f(members: "a")

--- collection-hint-let eval ---
#let xs: array<int> = (1, 2)
#test(xs, (1, 2))
// Error: 23-29 expected array<int>, found array containing string at index 0
#let ys: array<int> = ("a",)

--- collection-hint-converts-elements eval ---
// Elements are cast like scalar hints: an integer becomes a float.
#let f(xs: array<float>) = xs
#test(repr(f(xs: (1, 2.5))), "(1.0, 2.5)")

--- collection-hint-return eval ---
#let f() -> array<int> = (1, 2)
#test(f(), (1, 2))
// Error: 26-34 expected array<int>, found array containing string at index 1
// Hint: 26-34 `g` is declared to return `array<int>`
#let g() -> array<int> = (1, "a")
#g()

--- collection-hint-optional-element eval ---
#let f(xs: array<str?>) = xs
#test(f(xs: ("a", none)), ("a", none))
// Error: 8-12 expected array<str | none>, found array containing integer at index 0
#f(xs: (1,))

--- collection-hint-union-element eval ---
#let f(xs: array<int | str>) = xs
#test(f(xs: (1, "a")), (1, "a"))

--- collection-hint-optional-collection eval ---
#let f(xs: array<int>?) = xs
#test(f(), none)
#test(f(xs: (1,)), (1,))

--- collection-hint-nested eval ---
#let f(m: array<array<int>>) = m
#test(f(m: ((1, 2), (3,))), ((1, 2), (3,)))
// Error: 7-21 expected array<array<int>>, found array containing array at index 1
#f(m: ((1,), ("a",)))

--- collection-hint-dict eval ---
#let f(d: dictionary<int>) = d
#test(f(d: (a: 1, b: 2)), (a: 1, b: 2))
#test(f(d: (:)), (:))
// Error: 7-21 expected dictionary<int>, found dictionary containing string at key "b"
#f(d: (a: 1, b: "x"))

--- collection-hint-dict-with-keys eval ---
#let f(d: dictionary<str, int>) = d
#test(f(d: (a: 1)), (a: 1))
#let g(d: dictionary<str, array<int>>) = d
#test(g(d: (a: (1,))), (a: (1,)))
// Error: 7-18 expected dictionary<array<int>>, found dictionary containing array at key "a"
#g(d: (a: ("x",)))

--- collection-hint-dict-key-type eval ---
// Error: 22-25 dictionary keys are always strings
// Hint: 22-25 write `dictionary<V>` or `dictionary<str, V>`
#let f(d: dictionary<int, int>) = d

--- collection-hint-not-generic eval ---
// Error: 11-14 only array and dictionary take type arguments
#let f(x: int<str>) = x

--- collection-hint-dict-too-many eval ---
// Error: 11-36 dictionary takes one or two type arguments, the type of its values and optionally the type of its keys
#let f(x: dictionary<str, int, int>) = x

--- collection-hint-array-too-many eval ---
// Error: 11-26 array takes one type argument, the type of its elements
#let f(x: array<int, int>) = x

--- collection-hint-record-field eval ---
#record team(name: str, members: array<str> = ())
#test(team(name: "a", members: ("x",)).members, ("x",))
// Error: 27-31 expected array<str>, found array containing integer at index 0
#team(name: "a", members: (1,))

--- collection-hint-custom-type-field eval ---
#type club(name: str, tags: array<str>)
#test(club(name: "a", tags: ("x",)).tags, ("x",))
// Error: 24-28 expected array<str>, found array containing integer at index 0
#club(name: "a", tags: (1,))

--- collection-hint-element-custom-type eval ---
#record person(name: str)
#record team(members: array<person>)
#test(team(members: (person(name: "a"),)).members.len(), 1)
// Error: 16-22 expected array<person>, found array containing string at index 0
#team(members: ("a",))

--- collection-hint-enum-payload eval ---
#enum form(poly(_ points: array<int>), none_)
#test(form.poly((1, 2)).points, (1, 2))

--- collection-hint-field-path eval ---
#enum form(kreis(_ r: int), leer)
#let f(xs: array<form.kreis>) = xs
#test(f(xs: (form.kreis(1),)).len(), 1)

--- collection-hint-is eval ---
#test((1, 2) is array<int>, true)
#test((1, "a") is array<int>, false)
#test(() is array<int>, true)
#test(1 is array<int>, false)
#test((a: 1) is dictionary<int>, true)
#test((a: "x") is dictionary<int>, false)
#test((a: 1) is dictionary<str, int>, true)
#test((1, none) is array<int?>, true)
#test(((1,), (2,)) is array<array<int>>, true)
#test((1, 2) is array<int> | none, true)

--- collection-hint-repr eval ---
#test(repr((1,) is array<int>), "true")
#let f(_ xs: array<int | str>, _ d: dictionary<array<int>>) = none
// Error: 4-7 expected array<int | str>, found string
#f("a", (:))

--- collection-hint-match eval ---
#test(match (1, 2) { xs is array<int> => "ints", _ => "other" }, "ints")

--- collection-hint-comparison-unaffected eval ---
#let a = 1
#let b = 3
#test(a < b, true)
#test(a<=b, true)
#test(b>a, true)
#test(b > a, true)

--- collection-hint-label-unaffected paged ---
#let a = 1
Labels after an expression: #box[a] <lbl> and #[text]<other>.
#context test((query(<lbl>).len(), query(<other>).len()), (1, 1))

--- collection-hint-label-after-hint paged ---
#let f(x: int) = box[#x]
#f(x: 1)<lbl>
#context test(query(<lbl>).len(), 1)

--- collection-hint-edition-typst eval ---
// @edition typst
#let a = 1
#test(a < 2, true)
#let f(x: 1) = x
#test(f(), 1)
