// Test `if let` and `while let`.

--- if-let-markup paged ---
#let pair = (1, 2)
#let config = (title: "Report", author: none)

#if let (a, b) = pair [Pair of #a and #b] else [No pair]

#if let (a, b) = 5 [Pair of #a and #b] else [No pair]

#if let t = config.title [*#t*]

#if let name = config.author [by #name] else [anonymous]

#if let n is int = "7" [Number #n] else if let s is str = "7" [Text #s] else [Other]

--- if-let-basic eval ---
#test(if let x = 1 { x + 1 }, 2)
#test(if let (a, b) = (1, 2) { a + b } else { 0 }, 3)
#test(if let (a, b) = (1, 2, 3) { a + b } else { 0 }, 0)
#test(if let (a, b) = 5 { a + b } else { "no" }, "no")
#test(if let (a, b) = (1,) { a }, none)

--- if-let-literal eval ---
#let kind(x) = if let 0 = x { "zero" } else if let "a" | "b" = x { "letter" } else { "other" }
#test(kind(0), "zero")
#test(kind("b"), "letter")
#test(kind(3), "other")
#test(if let none = none { "none" }, "none")
#test(if let (1, x) = (1, 5) { x } else { 0 }, 5)
#test(if let (1, x) = (2, 5) { x } else { 0 }, 0)

--- if-let-else-if-chain eval ---
#let describe(x) = {
  if let (a, b) = x {
    "pair " + str(a + b)
  } else if x == 0 {
    "zero"
  } else if let n is int = x {
    "int " + str(n)
  } else if let (name: n) = x {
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

--- if-let-typed eval ---
#test(if let n is int = 5 { n } else { 0 }, 5)
#test(if let n is int = 5.0 { n } else { 0 }, 0)
#test(if let n is (int | float) = 2.5 { n } else { 0 }, 2.5)
#test(if let (x is int, y is str) = (1, "a") { y * x } else { "" }, "a")
#test(if let (x is int, y is str) = (1, 2) { y * x } else { "" }, "")

--- if-let-destructuring eval ---
#test(if let (first, ..rest) = (1, 2, 3) { (first, rest) }, (1, (2, 3)))
#test(if let (.., last) = (1, 2, 3) { last }, 3)
#test(if let (first, ..rest) = () { first } else { "empty" }, "empty")
#test(if let (a, (b, c)) = (1, (2, 3)) { a + b + c }, 6)
#test(if let (x: a, ..rest) = (x: 1, y: 2) { (a, rest) }, (1, (y: 2)))
#test(if let (x: a) = (y: 2) { a } else { "missing" }, "missing")
#test(if let (a, b) = (none, none) { (a, b) }, (none, none))

--- if-let-none-rule eval ---
// A bare binding does not match none.
#test(if let t = none { "some" } else { "none" }, "none")
#test(if let _ = none { "some" } else { "none" }, "none")
#test(if let (t) = none { "some" } else { "none" }, "none")
#test(if let (t,) | t = none { "some" } else { "none" }, "none")
#test(if let (t,) | t = 1 { t } else { "none" }, 1)

// Everything else does match.
#test(if let t = 0 { t } else { "none" }, 0)
#test(if let t = false { t } else { "none" }, false)
#test(if let t = "" { t } else { "none" }, "")
#test(if let _ = auto { "some" } else { "none" }, "some")

// Typed bindings follow their type.
#test(if let t is int = none { "some" } else { "none" }, "none")
#test(if let t is (int | none) = none { repr(t) } else { "no" }, "none")
#test(if let t is none = none { repr(t) } else { "no" }, "none")

// Destructuring never matches none.
#test(if let (a, b) = none { "some" } else { "none" }, "none")
#test(if let (..rest) = none { "some" } else { "none" }, "none")
#test(if let (x: a) = none { "some" } else { "none" }, "none")

// A literal none pattern matches none.
#test(if let none = none { "yes" } else { "no" }, "yes")

--- if-let-typed-union-needs-parens eval ---
// Error: 20-24 variable `t` is not bound in all alternatives
// Hint: 20-24 to match a union, wrap it in parentheses: `is (a | b)`
#if let t is int | none = none {}

--- if-let-shadowing eval ---
#let x = 1
#if let x = x + 1 { test(x, 2) }
#test(x, 1)

#let y = "outer"
#if let (y,) = ("inner",) { test(y, "inner") } else { test(y, "outer") }
#if let (y,) = 5 { test(y, "inner") } else { test(y, "outer") }
#test(y, "outer")

--- if-let-not-visible-after eval ---
#if let a = 1 {}
// Error: 2-3 unknown variable `a`
#a

--- if-let-not-visible-in-else eval ---
// Error: 31-32 unknown variable `a`
#if let (a,) = 5 { a } else { a }

--- if-let-closure eval ---
#let make(value) = if let (a, b) = value { () => a + b } else { () => 0 }
#test(make((1, 2))(), 3)
#test(make(5)(), 0)

--- if-let-closure-captures-scrutinee eval ---
#let x = 1
#let f() = if let x = x + 1 { x }
#test(f(), 2)

--- if-let-return eval ---
#let first-int(xs) = {
  for x in xs {
    if let n is int = x { return n }
  }
  none
}
#test(first-int(("a", 2.5, 3, 4)), 3)
#test(first-int(()), none)

--- while-let-consume eval ---
#let list = (1, 2, 3)
#let out = ()
#while let (head, ..rest) = list {
  list = rest
  out.push(head * 2)
}
#test(out, (2, 4, 6))
#test(list, ())

--- while-let-join eval ---
#let queue = ("a", "b", "c")
#test(while let (x, ..rest) = queue { queue = rest; x }, "abc")

--- while-let-none-stops eval ---
#let items = (1, 2)
#let n = 0
#while let x = items.at(n, default: none) {
  n += 1
}
#test(n, 2)

--- while-let-break-continue eval ---
#let list = (1, 2, 3, 4, 5, 6)
#let out = ()
#while let (head, ..rest) = list {
  list = rest
  if head == 2 { continue }
  if head == 5 { break }
  out.push(head)
}
#test(out, (1, 3, 4))
#test(list, (6,))

--- while-let-scope eval ---
#let list = (1, 2)
#while let (head, ..rest) = list { list = rest }
// Error: 2-6 unknown variable `head`
#head

--- while-let-closures eval ---
#let list = (1, 2, 3)
#let fs = ()
#while let (head, ..rest) = list {
  list = rest
  fs.push(() => head * 10)
}
#test(fs.map(f => f()), (10, 20, 30))

--- while-let-markup paged ---
#let list = ([a], [b], [c])
#while let (head, ..rest) = list [
  #(list = rest)
  - #head
]

--- while-let-always-matches eval ---
// Error: 8-17 pattern always matches
#while let x = 5 {}

--- while-let-always-matches-but-breaks eval ---
#test(while let x = 5 { break }, none)

--- while-let-limit eval ---
#let i = 0
// Error: 2-35 loop seems to be infinite
#while let x is int = i { i += 1 }

--- if-let-missing-eq eval ---
// Error: 15 expected equals sign
// Hint: 15 only a variable or a field access like `let a.b` can omit `= value`
#if let (a, b) {}

// Error: 13 expected equals sign
// Hint: 13 only a variable or a field access like `let a.b` can omit `= value`
#while let _ [a]

// Error: 10 expected equals sign
// Hint: 10 only a variable or a field access like `let a.b` can omit `= value`
#if let 1 {}

--- if-let-missing-pattern eval ---
// Error: 8 expected pattern
#if let = 5 {}

--- if-let-missing-value eval ---
// Error: 14 expected expression
// Error: 14 expected block
#{ if let x = }

--- if-let-path-pattern eval ---
// A path before `=` is a constant, unlike the shorthand `let a.b`.
#let modes = (draft: "draft", final: "final")
#let label(mode) = if let modes.draft = mode [D] else [F]
#test(label("draft"), [D])
#test(label("final"), [F])

#let mode = "draft"
#let n = 0
#while let modes.draft = mode {
  n += 1
  mode = "final"
}
#test(n, 1)

--- if-let-missing-body eval ---
// Error: 15 expected block
#if let x = {}

--- if-let-invalid-pattern eval ---
// Error: 10 expected equals sign
#if let 1 + 2 = 3 {}

// Error: 9-14 expected pattern, found function call
#if let a.b() = 3 {}

// Error: 9-12 expected pattern, found keyword `let`
// Hint: 9-12 keyword `let` is not allowed as an identifier; try `let_` instead
#if let let = 3 {}

--- if-let-duplicate-binding eval ---
// Error: 13-14 duplicate binding: a
#if let (a, a) = (1, 2) {}

--- if-let-shorthand eval ---
#let x = 1
#test(if let x { x + 1 }, 2)
#let config = (title: "Report", author: none, page: (size: "a4"))
#test(if let config.title { title }, "Report")
#test(if let config.page.size { size }, "a4")

--- if-let-shorthand-none eval ---
#let config = (author: none, page: none)
#let x = none
#test(if let x { "some" } else { "none" }, "none")
#test(if let config.author { "some" } else { "none" }, "none")

// A missing key or a none on the way also falls to the else branch.
#test(if let config.missing { "some" } else { "none" }, "none")
#test(if let config.page.size { "some" } else { "none" }, "none")
#test(if let config.missing.size { "some" } else { "none" }, "none")
#test(if let x.size { "some" } else { "none" }, "none")

--- if-let-shorthand-content-field eval ---
#let body = [Hello]
// Error: 14-18 text does not have field "nope"
#if let body.nope {}

--- if-let-shorthand-unknown-variable eval ---
// Error: 9-16 unknown variable `nowhere`
#if let nowhere.x {}

--- if-let-shorthand-shadowing eval ---
#let a = (a: 2)
#if let a.a { test(a, 2) } else { test(a, (a: 2)) }
#test(a, (a: 2))

#let x = 1
#if let x { x += 1; test(x, 2) }
#test(x, 1)

--- if-let-shorthand-not-visible-after eval ---
#let config = (subtitle: "Report")
#if let config.subtitle {}
// Error: 2-10 unknown variable `subtitle`
#subtitle

--- if-let-shorthand-else-if eval ---
#let describe(item) = {
  if let item.name {
    "named " + name
  } else if let item.id {
    "id " + str(id)
  } else {
    "anonymous"
  }
}
#test(describe((name: "x", id: 1)), "named x")
#test(describe((id: 1)), "id 1")
#test(describe((:)), "anonymous")

--- if-let-shorthand-closure eval ---
#let config = (title: "Report")
#let f() = if let config.title { () => title } else { () => none }
#test(f()(), "Report")
#let make(config) = if let config.title { () => title } else { () => "none" }
#test(make((:))(), "none")

--- if-let-shorthand-markup paged ---
#let config = (title: "Report", author: none)
#if let config.title [*#title*] \
#if let config.author [by #author] else [anonymous]

--- while-let-shorthand eval ---
#let node = (value: 1, next: (value: 2, next: (value: 3)))
#let out = ()
#while let node.next {
  out.push(node.value)
  node = next
}
#test(out, (1, 2))
#test(node, (value: 3))

--- if-let-shorthand-invalid eval ---
// Error: 9-13 expected variable or field access, found function call
// Hint: 9-13 to match the value of another expression, write `let pattern = value`
#if let f(x) {}

// Error: 12-22 expected variable or field access, found function call
// Hint: 12-22 to match the value of another expression, write `let pattern = value`
#while let list.at(0) [a]

// Error: 9-19 expected variable or field access, found binary expression
// Hint: 9-19 to match the value of another expression, write `let pattern = value`
#if let x.y is int {}

--- if-let-shorthand-multiline eval ---
#let config = (page: (size: "a4"))
#test(
  if let config
    .page
    .size { size },
  "a4",
)
