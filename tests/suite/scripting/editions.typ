// Test editions, which decide how parameters and `let` bindings are declared.

--- edition-fork-declarations eval ---
#let f(x, _ y: int, z = 1, w: int = 2, ..rest: int) = x + y + z + w + rest.pos().sum(default: 0)
#test(f(1, 2), 6)
#test(f(1, 2, 3, z: 0, w: 0), 6)
#let g = (_ a: str, b: str = "!") => a + b
#test(g("hi"), "hi!")
#let n: int = 5
#let _: str = "ignored"
#test(n, 5)

--- edition-fork-annotation eval ---
// @edition fork
#let f(x = 1) = x
#test(f(), 1)
#test(f(x: 2), 2)

--- edition-fork-declared-type-checked eval ---
#let f(x: int = 1) = x
// Error: 7-10 expected integer, found string
#f(x: "a")

--- edition-typst-named-default eval ---
// @edition typst
#let f(x, y: 2) = x + y
#test(f(1), 3)
#test(f(1, y: 3), 4)
#test(((a: 1) => a)(), 1)
#let g(x: int) = x
#test(g(), int)

--- edition-typst-keeps-fork-features eval ---
// @edition typst
#let f(x, y: none) -> int = y ?? x
#test(f(1), 1)
#test(f(1, y: 2), 2)
#test(match 3 { n if n > 2 => "big", _ => "small" }, "big")
#test(try { panic("no") } catch e { "caught" }, "caught")

--- edition-typst-is-in-declaration eval ---
// @edition typst
// Error: 10-16 `is` cannot declare a type
// Hint: 10-16 only the fork edition can declare types, as in `x: int`
#let f(x is int) = x

--- edition-typst-let-declared-type eval ---
// @edition typst
// Error: 7 expected semicolon or line break
#let n: int = 1

--- edition-unknown eval ---
// Warning: 1-17 unknown edition `2027`, using `fork` instead
// Hint: 1-17 the known editions are `typst` and `fork`
// @edition 2027
#let f(x = 1) = x
#test(f(), 1)

--- edition-typst-positional-not-by-name eval ---
// @edition typst
#let g(x, ..rest) = (x, rest.named())
#test(g(1, x: 2), (1, (x: 2)))
#let h(x) = x
// Error: 4-8 the argument `x` is positional
// Hint: 4-8 try removing `x:`
#h(x: 1)
