// Test field accessors like `.name`, which are short for `it => it.name`.

--- accessor-map eval ---
#let people = ((name: "Ada", age: 36), (name: "Alan", age: 41))
#test(people.map(.name), ("Ada", "Alan"))
#test(people.sorted(key: .age).rev().map(.name), ("Alan", "Ada"))
#test(people.filter(p => p.age > 40).map(.name), ("Alan",))

--- accessor-chain eval ---
#let people = ((name: "Ada", boss: (name: "Bo")), (name: "Cy", boss: none))
#test(people.slice(0, 1).map(.boss.name), ("Bo",))
#test(people.map(.boss?.name), ("Bo", none))

--- accessor-optional-dict eval ---
#test(((a: (:)), (a: none)).map(.a?.b), (none, none))
#test(((a: (b: 2)), (a: none)).map(.a?.b), (2, none))

--- accessor-value eval ---
#let name = .name
#test(type(name), function)
#test(name((name: "Ada")), "Ada")
#test((.x)((x: 2)), 2)
#test({ .x }((x: 3)), 3)

--- accessor-custom-type eval ---
#type point(_ x: int, y: int) {
  let length(p) = calc.sqrt(p.x * p.x + p.y * p.y)
}
#test((point(3, y: 4), point(1, y: 2)).map(.y), (4, 2))

--- accessor-content eval ---
#test(([= A], [= B]).map(.body), ([A], [B]))

--- accessor-edition-typst eval ---
// @edition typst
#test(((a: 1), (a: 2)).map(.a), (1, 2))

--- accessor-number eval ---
// A dot before a digit still starts a number.
#test(.5 + .5, 1.0)

--- accessor-method eval ---
// Error: 19-22 `len` is a method, not a field
// Hint: 19-22 call it with `.len()`
#("a", "bc").map(.len)

--- accessor-custom-method eval ---
#type point(_ x: int, y: int) {
  let length(p) = calc.sqrt(p.x * p.x + p.y * p.y)
}
// Error: 25-31 `length` is a method, not a field
// Hint: 25-31 call it with `.length()`
#(point(3, y: 4),).map(.length)

--- accessor-call eval ---
#test(("a", "bc").map(.len()), (1, 2))

--- accessor-method-call eval ---
#let people = ((name: "flo"), (name: "peter"))
#test(people.map(.name.capitalize()), ("Flo", "Peter"))
#test(people.map(.name.upper()), ("FLO", "PETER"))
#test(("ab", "c").map(.upper()), ("AB", "C"))

--- accessor-method-args eval ---
#test(("a,b", "c").map(.split(",")), (("a", "b"), ("c",)))
#test(("ab",).map(.at(1)), ("b",))

--- accessor-method-capture eval ---
#let sep = ","
#test(("a,b",).map(.split(sep)), (("a", "b"),))
#let f(xs) = xs.map(.split(sep))
#test(f(("a,b",)), (("a", "b"),))
#let g(sep, xs) = xs.map(.split(sep))
#test(g(";", ("a;b",)), (("a", "b"),))

--- accessor-method-middle eval ---
#test((" ab ",).map(.trim().len()), (2,))
#test(((name: " ab "),).map(.name.trim().len()), (2,))

--- accessor-method-optional eval ---
#test(((boss: "x"), (boss: none)).map(.boss?.upper()), ("X", none))

--- accessor-field-shadow eval ---
#let name = 1
#test(((name: "a"),).map(.name), ("a",))

--- accessor-method-arity eval ---
// Error: 20-21 expected string, regex, or none, found integer
#("a",).map(.split(1, 2))

--- accessor-method-mutating eval ---
// Error: 15-19 cannot mutate a temporary value
#((1,),).map(.push(2))

--- accessor-missing-field eval ---
// Error: 17-18 dictionary does not contain key "b"
#((a: 1),).map(.b)

--- accessor-arguments eval ---
// Error: 2-11 missing argument: it
#(.name)()

--- accessor-too-many-arguments eval ---
// Error: 15-16 unexpected argument
#(.name)((:), 2)
