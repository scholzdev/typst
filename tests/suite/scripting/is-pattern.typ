// Test `is` with patterns.

--- is-pattern-markup paged ---
#let pair = (1, 2)
#let config = (title: "Report", author: none)

#if pair is (a, b) [Pair of #a and #b] else [No pair]

#if 5 is (a, b) [Pair of #a and #b] else [No pair]

#if config is (title: t, ..) [*#t*]

#if config is (author: name is str, ..) [by #name] else [anonymous]

#let v = "7"
#if v is int [Number #v] else if v is str [Text #v] else [Other]

--- is-pattern-basic eval ---
#test((1, 2) is (_, _), true)
#test((1, 2, 3) is (_, _), false)
#test(5 is (_, _), false)
#test((1, 2) is not (_, _, _), true)
#test(if (1, 2) is (a, b) { a + b } else { 0 }, 3)
#test(if (1, 2, 3) is (a, b) { a + b } else { 0 }, 0)
#test(if 5 is (a, b) { a + b } else { "no" }, "no")
#test(if (1,) is (a, b) { a }, none)

--- is-pattern-value eval ---
// A name, a path, or a literal at the top is a value to test against.
#test(5 is int, true)
#test(none is int?, true)
#test("b" is "a" | "b", true)
#test(2.5 is (int | float), true)
#test(0 is 0, true)
#test(none is none, true)
#let modes = (draft: "draft", final: "final")
#test("draft" is modes.draft, true)
#test("final" is modes.draft, false)
#let x = 3
#test(3 is x, true)

--- is-pattern-literal eval ---
#test((1, 5) is (1, _), true)
#test((1, none) is (1, none), true)
#test(("b", 1) is ("a" | "b", _), true)
#test(if (1, 5) is (1, x) { x } else { 0 }, 5)
#test(if (2, 5) is (1, x) { x } else { 0 }, 0)
#let modes = (draft: "draft", final: "final")
#test(("draft", 1) is (modes.draft, _), true)

--- is-pattern-else-if-chain eval ---
#let describe(x) = {
  if x is (a, b) {
    "pair " + str(a + b)
  } else if x == 0 {
    "zero"
  } else if x is int {
    "int " + str(x)
  } else if x is (name: n) {
    "named " + n
  } else {
    "other"
  }
}

#test(describe((1, 2)), "pair 3")
#test(describe(0), "zero")
#test(describe(5), "int 5")
#test(describe((name: "x", extra: 1)), "named x")
#test(describe("hi"), "other")

--- is-pattern-typed eval ---
#test(if (1, "a") is (x is int, y is str) { y * x } else { "" }, "a")
#test(if (1, 2) is (x is int, y is str) { y * x } else { "" }, "")
#test((1, none) is (_ is int, _ is int?), true)
#test((2.5,) is (_ is (int | float),), true)

--- is-pattern-destructuring eval ---
#test(if (1, 2, 3) is (first, ..rest) { (first, rest) }, (1, (2, 3)))
#test(if (1, 2, 3) is (.., last) { last }, 3)
#test(if () is (first, ..rest) { first } else { "empty" }, "empty")
#test(if (1, (2, 3)) is (a, (b, c)) { a + b + c }, 6)
#test(if (x: 1, y: 2) is (x: a, ..rest) { (a, rest) }, (1, (y: 2)))
#test(if (y: 2) is (x: a) { a } else { "missing" }, "missing")
#test(if (none, none) is (a, b) { (a, b) }, (none, none))
#test(none is (..), false)
#test(none is (x: _), false)

--- is-pattern-and eval ---
#let p = (3, 4)
#test(if p is (x, y) and x > 0 { x + y } else { 0 }, 7)
#test(if p is (x, y) and x > 5 { x + y } else { 0 }, 0)
#test(if p is (x, _) and (x, 1) is (_, y) { x + y }, 4)
#test(if true and p is (x, y) and y == 4 { x }, 3)
#test(if false and p is (x, y) { x } else { "no" }, "no")

--- is-pattern-and-short-circuit eval ---
// The operand after `and` only runs if the pattern matches.
#test(if 5 is (x, y) and x / y > 1 { 1 } else { 2 }, 2)

--- is-pattern-shadowing eval ---
#let x = 1
#if (x + 1,) is (x,) { test(x, 2) }
#test(x, 1)

#let y = "outer"
#if ("inner",) is (y,) { test(y, "inner") } else { test(y, "outer") }
#if 5 is (y,) { test(y, "inner") } else { test(y, "outer") }
#test(y, "outer")

--- is-pattern-not-visible-after eval ---
#if (1,) is (a,) {}
// Error: 2-3 unknown variable `a`
#a

--- is-pattern-not-visible-in-else eval ---
// Error: 28-29 unknown variable `a`
#if 5 is (a,) { a } else { a }

--- is-pattern-closure eval ---
#let make(value) = if value is (a, b) { () => a + b } else { () => 0 }
#test(make((1, 2))(), 3)
#test(make(5)(), 0)

--- is-pattern-closure-captures eval ---
#let x = (1, 2)
#let f() = if x is (a, b) and a < b { () => a + b + x.len() }
#test(f()(), 5)

--- is-pattern-return eval ---
#let first-sum(xs) = {
  for x in xs {
    if x is (a, b) { return a + b }
  }
  none
}
#test(first-sum(("a", (1,), (2, 3), (4, 5))), 5)
#test(first-sum(()), none)

--- is-pattern-constructor eval ---
#enum form(kreis(r), leer)
#test(form.kreis(1pt) is form.kreis(_), true)
#test(form.leer is form.kreis(_), false)
#test(if form.kreis(2pt) is form.kreis(r) { r }, 2pt)

--- is-pattern-constructor-type eval ---
// The fields of a declared type destructure like the fields of a variant.
#type meldung(inhalt, art = "info")
#let m = meldung[Hallo]
#test(if m is meldung(inhalt: i, ..) { i }, [Hallo])
#test(m is meldung(_, ..), true)
#test(5 is meldung(_, ..), false)
#test(meldung([B], art: "fehler") is meldung(_, "fehler"), true)

--- is-pattern-constructor-call eval ---
// When the path is no type, the same shape is a call whose result the value
// is tested against.
#let h = heading(level: 1)[A]
#test(h is selector(heading), true)
#test(h is heading.where(level: 1), true)
#test(h is heading.where(level: 2), false)
#let level = 2
#test(heading(level: 2)[B] is heading.where(level: level), true)

--- is-pattern-constructor-call-not-argument eval ---
// Error: 21-27 this pattern cannot be an argument
// Hint: 21-27 parentheses after `is` only destructure if the path before them is a type or an enum variant with fields
// Hint: 21-27 otherwise, the path is called with the expressions in the parentheses
#test(5 is calc.abs((a, b)), false)

--- is-pattern-constructor-bindings-outside-condition eval ---
#type meldung(inhalt)
// Error: 25-35 bindings from `is` are only available in `if` and `while` conditions
// Hint: 25-35 a condition passes them on only through `and`, as in `if p is (x, y) and x > 0`
// Hint: 25-35 to only test the shape, use `_` instead of names, as in `(_, _)`
#let ok = meldung[A] is meldung(i)

--- is-pattern-call-value eval ---
// A call without names, `_`, or sinks stays an expression to test against.
#test(5 is calc.abs(-5), true)
#let pair(x) = (x, x)
#test((1, 1) is pair(1), true)
#test("a" is str.trim(" a "), true)
#let x = 2
#test((2, 2) is (pair(x)), true)

--- while-is-consume eval ---
#let list = (1, 2, 3)
#let out = ()
#while list is (head, ..rest) {
  list = rest
  out.push(head * 2)
}
#test(out, (2, 4, 6))
#test(list, ())

--- while-is-join eval ---
#let queue = ("a", "b", "c")
#test(while queue is (x, ..rest) { queue = rest; x }, "abc")

--- while-is-and eval ---
#let list = (3, 2, 0, 5)
#let out = ()
#while list is (head, ..rest) and head > 0 {
  list = rest
  out.push(head)
}
#test(out, (3, 2))

--- while-is-break-continue eval ---
#let list = (1, 2, 3, 4, 5, 6)
#let out = ()
#while list is (head, ..rest) {
  list = rest
  if head == 2 { continue }
  if head == 5 { break }
  out.push(head)
}
#test(out, (1, 3, 4))
#test(list, (6,))

--- while-is-scope eval ---
#let list = (1, 2)
#while list is (head, ..rest) { list = rest }
// Error: 2-6 unknown variable `head`
#head

--- while-is-closures eval ---
#let list = (1, 2, 3)
#let fs = ()
#while list is (head, ..rest) {
  list = rest
  fs.push(() => head * 10)
}
#test(fs.map(f => f()), (10, 20, 30))

--- while-is-markup paged ---
#let list = ([a], [b], [c])
#while list is (head, ..rest) [
  #(list = rest)
  - #head
]

--- while-is-always-true eval ---
// Error: 8-20 condition is always true
#while (5,) is (_,) {}

--- while-is-limit eval ---
#let i = 0
// Error: 2-27 loop seems to be infinite
#while i is int { i += 1 }

--- is-pattern-bindings-outside-condition eval ---
#let p = (1, 2)
// Error: 16-22 bindings from `is` are only available in `if` and `while` conditions
// Hint: 16-22 a condition passes them on only through `and`, as in `if p is (x, y) and x > 0`
// Hint: 16-22 to only test the shape, use `_` instead of names, as in `(_, _)`
#let ok = p is (a, b)

--- is-pattern-bindings-through-or eval ---
#let p = (1, 2)
// Error: 5-16 bindings from `is` are only available in `if` and `while` conditions
// Hint: 5-16 a condition passes them on only through `and`, as in `if p is (x, y) and x > 0`
// Hint: 5-16 to only test the shape, use `_` instead of names, as in `(_, _)`
#if p is (a, b) or true [#a]

// Error: 19-25 bindings from `is` are only available in `if` and `while` conditions
// Hint: 19-25 a condition passes them on only through `and`, as in `if p is (x, y) and x > 0`
// Hint: 19-25 to only test the shape, use `_` instead of names, as in `(_, _)`
#if false or p is (a, b) [#a]

// Error: 15-21 bindings from `is` are only available in `if` and `while` conditions
// Hint: 15-21 a condition passes them on only through `and`, as in `if p is (x, y) and x > 0`
// Hint: 15-21 to only test the shape, use `_` instead of names, as in `(_, _)`
#if not (p is (a, b)) [no]

--- is-pattern-bindings-in-guard eval ---
// Error: 25-29 bindings from `is` are only available in `if` and `while` conditions
// Hint: 25-29 a condition passes them on only through `and`, as in `if p is (x, y) and x > 0`
// Hint: 25-29 to only test the shape, use `_` instead of names, as in `(_, _)`
#match 1 { n if (n,) is (m,) => m }

--- is-not-pattern-bindings eval ---
// Error: 14-20 `is not` cannot bind names
// Hint: 14-20 to only test the shape, use `_` instead of names, as in `(_, _)`
#if 5 is not (a, b) [no]

--- is-pattern-unbound-name eval ---
// Error: 10-11 unknown variable `n`
// Hint: 10-11 after `is`, a bare name is a value to test against, like `int`
// Hint: 10-11 new names are only bound inside parentheses, as in `is (n, ..)`
#if 5 is n [#n]

--- is-pattern-union-needs-parens eval ---
// Error: 25-29 variable `t` is not bound in all alternatives
// Hint: 25-29 to match a union, wrap it in parentheses: `is (a | b)`
#if (1,) is (t is int | none,) {}

--- is-pattern-duplicate-binding eval ---
// Error: 19-20 duplicate binding: a
#if (1, 2) is (a, a) {}

--- if-let-pattern eval ---
// Error: 5-8 unexpected keyword `let`
// Hint: 5-8 to match a pattern, use `is`, as in `if pair is (a, b) { .. }`
#if let (a, b) = (1, 2) {}

--- while-let eval ---
// Error: 8-11 unexpected keyword `let`
// Hint: 8-11 to match a pattern, use `is`, as in `if pair is (a, b) { .. }`
#while let x = none {}

--- if-let-typst-edition eval ---
// @edition typst
// Error: 5-8 unexpected keyword `let`
// Hint: 5-8 to match a pattern, use `is`, as in `if pair is (a, b) { .. }`
#if let x = 1 {}
