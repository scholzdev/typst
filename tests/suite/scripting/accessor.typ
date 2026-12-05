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
// Hint: 19-22 a field accessor only reads fields
// Hint: 19-22 use a function instead, as in `it => it.len()`
#("a", "bc").map(.len)

--- accessor-custom-method eval ---
#type point(_ x: int, y: int) {
  let length(p) = calc.sqrt(p.x * p.x + p.y * p.y)
}
// Error: 25-31 `length` is a method, not a field
// Hint: 25-31 a field accessor only reads fields
// Hint: 25-31 use a function instead, as in `it => it.length()`
#(point(3, y: 4),).map(.length)

--- accessor-call eval ---
// Error: 11-15 a field accessor cannot call a method
// Hint: 11-15 use a function instead, as in `it => it.len(..)`
#(1,).map(.len())

--- accessor-missing-field eval ---
// Error: 17-18 dictionary does not contain key "b"
#((a: 1),).map(.b)

--- accessor-arguments eval ---
// Error: 2-11 missing argument: it
#(.name)()

--- accessor-too-many-arguments eval ---
// Error: 15-16 unexpected argument
#(.name)((:), 2)
