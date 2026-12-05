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
#let greet(name: str, age: int?) = (name, age)
#test(greet("Ada"), ("Ada", none))
#test(greet("Ada", 36), ("Ada", 36))
#test(greet(name: "Ada"), ("Ada", none))
#test(greet(age: 41, name: "Alan"), ("Alan", 41))
#test(greet("Ada", age: 36), ("Ada", 36))
#let pick(a: int, b: int?, c: int?) = (a, b, c)
#test(pick(1), (1, none, none))
#test(pick(1, 2), (1, 2, none))
#test(pick(1, c: 3), (1, none, 3))
#let tail(a: int?, ..rest) = (a, rest.pos())
#test(tail(), (none, ()))
#test(tail(1, 2), (1, (2,)))
#let first(x, ..rest) = (x, rest.pos())
#test(first(1, x: 2), (2, (1,)))
#let maybe(x: int?) = x
#test(maybe(), none)
#test(maybe(x: none), none)

--- params-positional-by-name-missing eval ---
#let greet(name: str, age: int?) = name
// Error: 2-9 missing argument: name
#greet()

--- params-positional-by-name-twice eval ---
#let greet(name: str) = name
// Error: 8-11 unexpected argument
// Hint: 8-11 `name` is already passed by name
#greet("a", name: "b")

--- params-positional-by-name-type eval ---
#let greet(name: str) = name
// Error: 14-15 expected string, found integer
#greet(name: 1)

--- params-optional-before-required eval ---
// Error: 17-23 a required parameter cannot follow an optional one
// Hint: 17-23 put the optional parameters last, as in `(name: str, age: int?)`
#let f(a: int?, b: int) = a

--- params-optional-before-pattern eval ---
// Error: 17-23 a required parameter cannot follow an optional one
// Hint: 17-23 put the optional parameters last, as in `(name: str, age: int?)`
#let f(a: int?, (x, y), b = 1) = a

--- params-optional-too-many eval ---
#let f(a: int?) = a
// Error: 7-8 unexpected argument
#f(1, 2)
