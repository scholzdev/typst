// Test `if let`, which unwraps a value that is not `none`.

--- if-let-some eval ---
#test(if let x = 1 { x + 1 } else { 0 }, 2)
#test(if let x = false { x } else { 0 }, false)
#test(if let x = 1 { x }, 1)
#test(if let x = none { x }, none)

--- if-let-none eval ---
#test(if let x = none { 1 } else { 2 }, 2)

--- if-let-shorthand eval ---
#let opt = (1, 2).at(5, default: none)
#test(if let opt { opt } else { "none" }, "none")
#let opt = 3
#test(if let opt { opt + 1 }, 4)

--- if-let-shorthand-shadows eval ---
#let opt = (a: 1).at("a", default: none)
#if let opt { test(type(opt), int) }
#test(opt, 1)

--- if-let-binding-scope eval ---
#let x = "outer"
#if let x = 1 { test(x, 1) }
#test(x, "outer")

--- if-let-else-unbound eval ---
// Error: 31-32 unknown variable `y`
#if let y = none { y } else { y }

--- if-let-else-if-let eval ---
#let pick(a, b) = if let x = a { x } else if let y = b { y * 10 } else { 0 }
#test(pick(1, 2), 1)
#test(pick(none, 2), 20)
#test(pick(none, none), 0)

--- if-let-closure-capture eval ---
#let f = if let x = 5 { () => x + 1 }
#test(f(), 6)
#let opt = 7
#let g = if let opt { () => opt * 2 }
#test(g(), 14)

--- if-let-record-field eval ---
#record person(name: str, advisor: str?)
#let p = person(name: "a", advisor: none)
#test(if let a = p.advisor { a } else { "none" }, "none")
#let q = person(name: "a", advisor: "b")
#test(if let a = q.advisor { a } else { "none" }, "b")

--- if-let-unknown-shorthand eval ---
// Error: 9-16 unknown variable `missing`
#if let missing { missing }

--- if-let-and eval ---
#test(if let x = true and false { x } else { 0 }, false)

--- if-let-content-body eval ---
#let name(x) = x
#let s = "a"
#test(if let t = s [#t], [#s])
#test(if let s [#s] else [none], [#"a"])
#test(if let t = name(s) [#t], [#s])
#let s = none
#test(if let s [x] else [none], [none])
