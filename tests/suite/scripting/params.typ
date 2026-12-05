--- param-underscore-missing-argument eval ---
// Error: 18-21 missing argument: pattern parameter
#let f(a = 10) = a() + 1
#f(a: _ => 5)

--- params-sink-named eval ---
// ... but this was.
#let f(..x) = {}
#f(arg: 1)

--- params-sink-unnamed eval ---
// unnamed spread
#let f(.., a) = a
#test(f(1, 2, 3), 3)

// This wasn't allowed before the bug fix ...
#let f(..) = 2
#test(f(arg: 1), 2)

--- params-sink-bool-invalid eval ---
// Error: 10-14 expected pattern, found boolean
#let f(..true) = none

--- params-sink-multiple-invalid eval ---
// Error: 13-16 only one argument sink is allowed
#let f(..a, ..b) = none

--- params-sink-at-start eval ---
// Spread at beginning.
#{
  let f(..a, b) = (a, b)
  test(repr(f(1)), "(arguments(), 1)")
  test(repr(f(1, 2, 3)), "(arguments(1, 2), 3)")
  test(repr(f(1, 2, 3, 4, 5)), "(arguments(1, 2, 3, 4), 5)")
}

--- params-sink-in-middle eval ---
// Spread in the middle.
#{
  let f(a, ..b, c) = (a, b, c)
  test(repr(f(1, 2)), "(1, arguments(), 2)")
  test(repr(f(1, 2, 3, 4, 5)), "(1, arguments(2, 3, 4), 5)")
}

--- params-sink-unnamed-empty eval ---
// Unnamed sink should just ignore any extra arguments.
#{
  let f(a, b = 5, ..) = (a, b)
  test(f(4), (4, 5))
  test(f(10, b: 11), (10, 11))
  test(f(13, 20, b: 12), (13, 12))
  test(f(15, b: 16, c: 13), (15, 16))
}

--- params-sink-missing-arguments eval ---
#{
  let f(..a, b, c, d) = none

  // Error: 3-10 missing argument: d
  f(1, 2)
}

--- params-missing-arguments-with eval ---
#{
  let f(a, b, c) = none
  let f = f.with(1)
  // Error: 3-7 missing argument: c
  f(2)
}

--- params-missing-arguments-with-callback eval trace ---
#{
  // Error: 8-17 missing argument: c
  let f(a, b, c) = none
  let f = f.with(1)
  // Trace: 3-24 (2) while calling `position`
  // Trace: 22-23 (1) while calling `f`
  (1, 2, 3).position(f)
}

--- issue-1029-parameter-destructuring eval ---
// Test that underscore works in parameter patterns.
#test((1, 2, 3).zip((1, 2, 3)).map(((_, x)) => x), (1, 2, 3))

--- issue-1351-parameter-dictionary eval ---
// Error: 17-22 expected pattern, found string
#let foo((test: "bar")) = {}

--- params-positional-by-name eval ---
#let greet(_ name: str, _ age: int?) = (name, age)
#test(greet("Ada"), ("Ada", none))
#test(greet("Ada", 36), ("Ada", 36))
#test(greet(name: "Ada"), ("Ada", none))
#test(greet(age: 41, name: "Alan"), ("Alan", 41))
#test(greet("Ada", age: 36), ("Ada", 36))
#let pick(_ a: int, _ b: int?, _ c: int?) = (a, b, c)
#test(pick(1), (1, none, none))
#test(pick(1, 2), (1, 2, none))
#test(pick(1, c: 3), (1, none, 3))
#let tail(_ a: int?, ..rest) = (a, rest.pos())
#test(tail(), (none, ()))
#test(tail(1, 2), (1, (2,)))
#let first(x, ..rest) = (x, rest.pos())
#test(first(1, x: 2), (2, (1,)))
#let maybe(_ x: int?) = x
#test(maybe(), none)
#test(maybe(x: none), none)

--- params-positional-by-name-missing eval ---
#let greet(_ name: str, _ age: int?) = name
// Error: 2-9 missing argument: name
#greet()

--- params-positional-by-name-twice eval ---
#let greet(_ name: str) = name
// Error: 8-11 unexpected argument
// Hint: 8-11 `name` is already passed by name
#greet("a", name: "b")

--- params-positional-by-name-type eval ---
#let greet(_ name: str) = name
// Error: 14-15 expected string, found integer
#greet(name: 1)

--- params-optional-before-required eval ---
// Error: 19-27 a required parameter cannot follow an optional one
// Hint: 19-27 put the optional parameters last, as in `(_ name: str, _ age: int?)`
#let f(_ a: int?, _ b: int) = a

--- params-optional-before-pattern eval ---
// Error: 19-25 a required parameter cannot follow an optional one
// Hint: 19-25 put the optional parameters last, as in `(_ name: str, _ age: int?)`
#let f(_ a: int?, (x, y), b = 1) = a

--- params-optional-too-many eval ---
#let f(_ a: int?) = a
// Error: 7-8 unexpected argument
#f(1, 2)

--- params-named-typed eval ---
#let greet(name: str, age: int?, title: str = "Dr.") = (title, name, age)
#test(greet(name: "Ada"), ("Dr.", "Ada", none))
#test(greet(name: "Ada", age: 36), ("Dr.", "Ada", 36))
#test(greet(age: 41, name: "Alan", title: ""), ("", "Alan", 41))
#let opt(b: int? = 2) = b
#test(opt(), 2)
#test(opt(b: none), none)
#let mixed(_ a: int, b: int, c) = (a, b, c)
#test(mixed(1, 3, b: 2), (1, 2, 3))

--- params-named-typed-missing eval ---
#let greet(name: str) = name
// Error: 2-9 missing argument: name
// Hint: 2-9 pass it by name, as in `name: ..`
#greet()

--- params-named-typed-positional eval ---
#let greet(name: str) = name
// Error: 8-13 unexpected argument
#greet("Ada", name: "Bob")

--- params-named-typed-type eval ---
#let greet(name: str, age: int?) = name
// Error: 26-29 expected integer or none, found string
#greet(name: "Ada", age: "x")

--- params-label-default eval ---
// Error: 8-15 a parameter with a default is named
// Hint: 8-15 remove the `_`
#let f(_ a = 1) = a

--- params-label-untyped eval ---
// Error: 8-9 `_` can only mark a typed parameter as positional
// Hint: 8-9 a parameter without a type is already positional
#let f(_ a) = a
