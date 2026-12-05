// Test function types like `int -> bool`.

--- func-type-let eval ---
#let positive: int -> bool = x => x > 0
#test(positive(2), true)
#let first: (array, int) -> int = (values, i) => values.at(i)
#test(first((1, 2), 0), 1)
#let greeting: () -> content = () => [Hello]
#test(greeting(), [Hello])

--- func-type-param eval ---
#let apply(f: int -> int, x: int) -> int = f(x)
#test(apply(x => x * 2, 3), 6)
#test(apply(calc.abs, -3), 3)

--- func-type-return eval ---
#let adder(x: int) -> int -> int = y => x + y
#test(adder(1)(2), 3)

--- func-type-is eval ---
#test((x => x) is int -> int, true)
#test(((x, y) => x) is int -> int, false)
#test(((x, y) => x) is (int, int) -> int, true)
#test((() => 1) is () -> int, true)
#test((() => 1) is int -> int, false)
#test(5 is int -> int, false)
#test(calc.abs is int -> int, true)
#test(heading is content -> content, true)
#test(heading is (content, content) -> content, false)

--- func-type-arity eval ---
// A sink takes any number of arguments. Named parameters don't count.
#test(((..xs) => 1) is (int, int, int) -> int, true)
#test(((x, y = 1) => x) is int -> int, true)
#test(((x, ..xs) => x) is () -> int, false)
// Arguments applied with `with` don't count either.
#test(((a, b) => a).with(1) is int -> int, true)
#test(((a, b) => a).with(1, 2) is () -> int, true)

--- func-type-param-types eval ---
// A typed parameter must take the values of the function type's parameter,
// possibly by conversion. An untyped one takes anything.
#test(((x: int) => x) is int -> int, true)
#test(((x: int) => x) is str -> int, false)
#test(((x: int | str) => x) is int -> int, true)
#test(((x: int) => x) is (int | str) -> int, false)
#test(((x: float) => x) is int -> float, true)
#test(((x: content) => x) is str -> content, true)
#test(((x: int?) => x) is none -> int, true)
#test(((..xs: int) => xs) is (int, int) -> array, true)
#test(((..xs: int) => xs) is (int, str) -> array, false)

--- func-type-return-types eval ---
// A declared return type must only allow values of the function type's
// return type. An undeclared one allows anything.
#let one() -> int = 1
#let maybe() -> int? = none
#test(one is () -> int, true)
#test(one is () -> int?, true)
#test(one is () -> str, false)
#test(maybe is () -> int, false)
#test(maybe is () -> int | none, true)
#test((() => 1) is () -> str, true)
#test(heading is content -> str, false)

--- func-type-nested eval ---
// The arrow is right-associative, and parameters are contravariant.
#let curried(x: int) -> int -> int = y => x + y
#test(curried is int -> int -> int, true)
#test(curried is int -> (int -> int), true)
#test(curried is (int -> int) -> int, false)
#let twice(f: int -> int, x: int) -> int = f(f(x))
#test(twice is (int -> int, int) -> int, true)
#test(twice is ((int | str) -> int, int) -> int, true)
#test(twice is (str -> int, int) -> int, false)

--- func-type-union eval ---
#test((x => x) is (int -> int) | none, true)
#test(none is (int -> int)?, true)
#test(5 is (int -> int)?, false)
#let maybe-apply(x: int, f: (int -> int)?) -> int = if f == none { x } else { f(x) }
#test(maybe-apply(1), 1)
#test(maybe-apply(1, none), 1)
#test(maybe-apply(1, x => x + 1), 2)

--- func-type-match eval ---
#let describe(v) = match v {
  f is (int -> int) => "unary",
  f is ((int, int) -> int) => "binary",
  _ => "other",
}
#test(describe(x => x), "unary")
#test(describe((x, y) => x), "binary")
#test(describe(5), "other")

--- func-type-if-is eval ---
#let f = (a, b) => a + b
#test(if f is (int, int) -> int { f(1, 2) } else { 0 }, 3)

--- func-type-arity-error eval ---
// Error: 23-37 expected int -> bool, found function
// Hint: 23-37 the function takes 2 positional arguments, but the type has 1
#let f: int -> bool = (x, y) => true

--- func-type-param-error eval ---
// Error: 30-49 expected (int, str) -> bool, found function
// Hint: 30-49 parameter `y` takes int, not str
#let f: (int, str) -> bool = (x, y: int) => true

--- func-type-return-error eval ---
#let name() -> str = "a"
#let f(g: () -> int?) = g
// Error: 4-8 expected () -> int | none, found function
// Hint: 4-8 the function returns str, not int | none
#f(name)

--- func-type-repr eval ---
// The arrow is right-associative, so the inner function type needs no
// parentheses.
#let f(g: ((int | str) -> (bool -> none))?) = g
// Error: 4-5 expected (int | str) -> bool -> none or none, found integer
#f(1)

--- func-type-named-error eval ---
// Error: 9-17 a function type cannot have named parameters
// Hint: 9-17 list the parameter types, as in `(int, str) -> bool`
#let f: (x: int) -> bool = x => true

--- func-type-sink-error eval ---
// Error: 9-16 a function type cannot have an argument sink
#let f: (..int) -> bool = x => true

--- func-type-outside-type eval ---
// Error: 7 a return type can only follow the parameters of a function
// Hint: 7 only a function defined with `let` can declare a return type, as in `let f(x) -> int = ..`
#(int -> bool)

--- func-type-param-in-let-function eval ---
// The arrow in a parameter type doesn't end the parameter list.
#let f(g: int -> bool) -> int = if g(1) { 1 } else { 0 }
#test(f(x => true), 1)
#let h(g: int -> bool = x => true) -> bool = g(1)
#test(h(), true)

--- func-type-no-spaces eval ---
// A hyphen before `>` ends an identifier and starts the arrow.
#let f(g:int->bool)->int->int = x => x
#test(f is (int -> bool) -> int -> int, true)
