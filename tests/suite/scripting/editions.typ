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
#test(try { panic("no") } catch e { "caught" }, "caught")

--- edition-typst-is-in-declaration eval ---
// @edition typst
// `is` is not a keyword here, so a parameter cannot be followed by it.
// Error: 9 expected comma
// Error: 12 expected comma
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

--- edition-typst-fork-words-are-identifiers eval ---
// @edition typst
// `match`, `revoke` and `is` are keywords only in the fork edition.
#let match = 1
#test(match, 1)
// Warning: 6-8 `is` will likely become a keyword in future versions and will not be allowed as an identifier
// Hint: 6-8 rename this variable to avoid future errors
// Hint: 6-8 try `is_` instead
#let is(x) = x
#test(is(1), 1)
#let f(revoke) = revoke
#test(f(2), 2)
#let dict = (match: 3, is: 4, revoke: 5)
#test(dict.match + dict.is + dict.revoke, 12)

--- param-value-as-type-none eval ---
// In the fork edition, `logo: none` declares a type and not a default.
// Error: 37-40 expected none, found content
// Hint: 14-18 `none` is declared as the type of `logo` here, it is not a default
// Hint: 37-40 to give `logo` a default, write `logo = none`
// Hint: 37-40 to also accept other values, declare the type: `logo: content | none = none`
#let f(logo: none) = logo; #f(logo: [x])

--- param-value-as-type-other eval ---
// Error: 36-41 expected 1pt, found string
// Hint: 14-17 `1pt` is declared as the type of `size` here, it is not a default
// Hint: 36-41 to give `size` a default, write `size = 1pt`
// Hint: 36-41 to also accept other values, declare the type: `size: str | length = 1pt`
#let g(size: 1pt) = size; #g(size: "big")

--- param-declared-type-no-hint eval ---
#let h(n: int) = n
// Error: 7-10 expected integer, found string
#h(n: "a")
#let i(logo: content | none = none) = logo
#test(i(logo: [x]), [x])
#test(i(), none)

--- param-default-typst-edition-no-hint eval ---
// @edition typst
#let f(logo: none) = logo
#test(f(logo: 1), 1)
