// Test return types on functions defined with `let`.

--- return-type eval ---
#let scaled(size: length, factor: float) -> length = size * factor
#test(scaled(2pt, 1.5), 3pt)
#let double(x: int) -> int = x * 2
#test(double(3), 6)

--- return-type-converts eval ---
// The returned value is cast like an argument of a typed parameter.
#let one() -> float = 1
#test(one(), 1.0)
#test(type(one()), float)
#let as-content() -> content = "text"
#test(as-content(), [text])

--- return-type-explicit-return eval ---
#let sign(x: int) -> str = {
  if x < 0 {
    return "negative"
  }
  "positive"
}
#test(sign(-2), "negative")
#test(sign(2), "positive")

--- return-type-optional eval ---
#let position(values, value) -> int? = {
  for (i, v) in values.enumerate() {
    if v == value { return i }
  }
}
#test(position((3, 4), 4), 1)
#test(position((3, 4), 5), none)

--- return-type-union eval ---
#let level(x) -> "low" | "high" = if x < 5 { "low" } else { "high" }
#test(level(1), "low")
#test(level(9), "high")
#let either(x) -> int | str = x
#test(either(1), 1)
#test(either("a"), "a")
#let parens(x) -> (int | str)? = x
#test(parens(none), none)

--- return-type-custom eval ---
#type point(x: int, y: int)
#let origin() -> point = point(0, 0)
#test(origin() is point, true)
#let maybe-point(x) -> point? = if x { point(1, 2) }
#test(maybe-point(false), none)
#test(maybe-point(true).y, 2)

--- return-type-recursion eval ---
#let factorial(n: int) -> int = if n <= 1 { 1 } else { n * factorial(n - 1) }
#test(factorial(5), 120)
#let is-even(n) -> bool = if n == 0 { true } else { is-odd(n - 1) }
#let is-odd(n) -> bool = if n == 0 { false } else { is-even(n - 1) }
#test(is-even(10), true)
#test(is-odd(7), true)

--- return-type-spacing eval ---
#let compact(x)->int=x
#let spaced(x)  ->  int  =  x
#let optional(x)->int?=x
#test(compact(1), 1)
#test(spaced(1), 1)
#test(optional(none), none)

--- return-type-mismatch-body eval ---
// Error: 44-51 expected length, found string
// Hint: 44-51 `area` is declared to return `length`
#let area(b: length, h: float) -> length = "large"
#area(1pt, 2.0)

--- return-type-mismatch-body-span eval ---
// Error: 19-22 expected integer, found string
// Hint: 19-22 `f` is declared to return `int`
#let f() -> int = "a"
#f()

--- return-type-mismatch-return eval ---
#let f(x) -> int = {
  if x {
    // Error: 12-16 expected integer, found string
    // Hint: 12-16 `f` is declared to return `int`
    return "no"
  }
  1
}
#test(f(false), 1)
#f(true)

--- return-type-mismatch-nested eval ---
#let f(xs) -> int = {
  for x in xs {
    if x > 1 {
      while true {
        // Error: 16-23 expected integer, found float
        // Hint: 16-23 `f` is declared to return `int`
        return x * 1.5
      }
    }
  }
  0
}
#test(f((0, 1)), 0)
#f((0, 2))

--- return-type-mismatch-implicit-none eval ---
// Error: 19-21 expected string, found none
// Hint: 19-21 `f` is declared to return `str`
#let f() -> str = {}
#f()

--- return-type-mismatch-conditional-none eval ---
// Error: 20-32 expected string, found none
// Hint: 20-32 `f` is declared to return `str`
#let f(x) -> str = if x { "a" }
#test(f(true), "a")
#f(false)

--- return-type-mismatch-bare-return eval ---
// Error: 21-27 expected integer, found none
// Hint: 21-27 `f` is declared to return `int`
#let f() -> int = { return }
#f()

--- return-type-mismatch-union eval ---
// Error: 30-39 expected "low" or "high"
// Hint: 30-39 `f` is declared to return `"low" | "high"`
#let f() -> "low" | "high" = { "mid" }
#f()

--- return-type-mismatch-custom eval ---
#type point(x: int, y: int)
// Error: 21-22 expected point, found integer
// Hint: 21-22 `f` is declared to return `point`
#let f() -> point = 1
#f()

--- return-type-invalid-pattern eval ---
// Error: 13-23 regular expressions cannot be used as patterns
// Hint: 13-23 use a string to match a string literally
#let f() -> regex("a") = 1

--- return-type-unnamed-closure eval ---
// Error: 14-20 an unnamed function cannot have a return type
// Hint: 14-20 only a function defined with `let` can declare a return type, as in `let f(x) -> int = ..`
#let f = (x) -> int => x

--- return-type-without-params eval ---
// Error: 8-14 a return type can only follow the parameters of a function
// Hint: 8-14 only a function defined with `let` can declare a return type, as in `let f(x) -> int = ..`
#let x -> int = 1

--- return-type-in-expression eval ---
// Error: 17-21 a return type can only follow the parameters of a function
// Hint: 17-21 only a function defined with `let` can declare a return type, as in `let f(x) -> int = ..`
#{ let a = 1; a -> b }

--- return-type-hyphenated-name eval ---
// Without a space, a hyphen before `>` still starts the arrow instead of
// ending the identifier.
// Error: 16-19 a return type can only follow the parameters of a function
// Hint: 16-19 only a function defined with `let` can declare a return type, as in `let f(x) -> int = ..`
#{ let a = 1; a->b }
#let f(x)->int = x
#test(f(1), 1)

--- return-type-missing eval ---
// Error: 12 expected expression
#let f() -> = 1
