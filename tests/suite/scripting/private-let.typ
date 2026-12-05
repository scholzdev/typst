// Test private bindings, which a file can use but does not export.

--- private-let-use eval ---
#import "modules/private.typ": double, shown, odd, make
#test(double(3), 6)
#test(shown, "hidden!")
#test(odd(3), true)
#test(make().text, "t")

--- private-let-wildcard eval ---
#import "modules/private.typ": *
#test(double(2), 4)
#test(shown, "hidden!")
#test(odd(4), false)

--- private-let-wildcard-hides eval ---
#import "modules/private.typ": *
// Error: 2-8 unknown variable `helper`
#helper

--- private-let-wildcard-hides-destructured eval ---
#import "modules/private.typ": *
// Error: 2-4 unknown variable `pa`
#pa

--- private-let-wildcard-hides-mutual eval ---
#import "modules/private.typ": *
// Error: 2-6 unknown variable `even`
#even

--- private-let-import-item eval ---
// Error: 32-38 `helper` is private in private.typ
// Hint: 32-38 only the file that defines a private binding can use it
#import "modules/private.typ": helper

--- private-let-import-items eval ---
// Error: 40-46 `secret` is private in private.typ
// Hint: 40-46 only the file that defines a private binding can use it
// Error: 48-53 `token` is private in private.typ
// Hint: 48-53 only the file that defines a private binding can use it
#import "modules/private.typ": double, secret, token

--- private-let-import-renamed eval ---
// Error: 32-37 `color` is private in private.typ
// Hint: 32-37 only the file that defines a private binding can use it
#import "modules/private.typ": color as c

--- private-let-field eval ---
#import "modules/private.typ" as m
#test(m.double(1), 2)
// Error: 4-10 `helper` is private in private.typ
// Hint: 4-10 only the file that defines a private binding can use it
#m.helper(1)

--- private-let-nested-import eval ---
#import "modules/private.typ" as m
// Error: 12-14 `pb` is private in private.typ
// Hint: 12-14 only the file that defines a private binding can use it
#import m: pb

--- private-let-same-file eval ---
#private let x = 1
#private let f(y) = x + y
#test(f(1), 2)
#private let (a, b) = (3, 4)
#test(a + b, 7)

--- private-let-shadow eval ---
// A later public binding replaces a private one and vice versa.
#private let x = 1
#let x = 2
#test(x, 2)

--- private-let-markup paged ---
#private let name = "World"
Hello #name!

--- private-let-in-block eval ---
#{
  // Error: 3-10 `private` is only allowed at the top level of a file
  // Hint: 3-10 bindings in blocks and functions are never visible to other files
  private let x = 1
}

--- private-let-in-function eval ---
// Error: 13-20 `private` is only allowed at the top level of a file
// Hint: 13-20 bindings in blocks and functions are never visible to other files
#let f() = (private let x = 1)
#f()

--- private-type-in-block eval ---
#{
  // Error: 3-10 `private` is only allowed at the top level of a file
  // Hint: 3-10 bindings in blocks and functions are never visible to other files
  private type point(x)
}

--- private-type-same-file eval ---
#let make() = token("a")
#private type token(_ text: str)
#private enum color(red, green)
#test(make().text, "a")
#test(color.red is color, true)

--- private-let-code-block eval ---
#{
  let private = 1
  test(private + 1, 2)
}

--- private-ident eval ---
// `private` is a normal identifier unless `let` follows.
#let private = 5
#test(private, 5)
#let f(private) = private * 2
#test(f(2), 4)
#let d = (private: 1)
#test(d.private, 1)

--- private-ident-newline eval ---
#let private = "a"
#let f() = {
  private
  let x = "b"
  x
}
#test(f(), "ab")

--- private-without-let eval ---
// Error: 2-9 unknown variable `private`
#private; let x = 1
