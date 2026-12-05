// Test recursive function calls.

--- recursion-named eval ---
// Test with named function.
#let fib(n) = {
  if n <= 2 {
    1
  } else {
    fib(n - 1) + fib(n - 2)
  }
}

#test(fib(10), 55)

--- recursion-unnamed-invalid eval ---
// Test with unnamed function.
// Error: 17-18 unknown variable `f`
#let f = (n) => f(n - 1)
#f(10)

--- recursion-named-returns-itself eval ---
// Test capturing with named function.
#let f = 10
#let f() = f
#test(type(f()), function)

--- recursion-unnamed-does-not-return-itself eval ---
// Test capturing with unnamed function.
#let f = 10
#let f = () => f
#test(type(f()), int)

--- recursion-shadowing eval ---
// Test redefinition.
#let f(x) = "hello"
#let f(x) = if x != none { f(none) } else { "world" }
#test(f(1), "world")

--- recursion-maximum-depth eval ---
// Error: 15-21 maximum function call depth exceeded
#let rec(n) = rec(n) + 1
#rec(1)

--- recursion-via-include-in-layout paged ---
// Test cyclic imports during layout.
// Error: 2-38 maximum show rule depth exceeded
// Hint: 2-38 maybe a show rule matches its own output
// Hint: 2-38 maybe there are too deeply nested elements
#layout(_ => include "recursion.typ")

--- recursion-show-math paged ---
// Test recursive show rules.
// Error: 22-25 maximum show rule depth exceeded
// Hint: 22-25 maybe a show rule matches its own output
// Hint: 22-25 maybe there are too deeply nested elements
#show math.equation: $x$
$ x $

--- recursion-show-math-realize paged ---
// Error: 22-33 maximum show rule depth exceeded
// Hint: 22-33 maybe a show rule matches its own output
// Hint: 22-33 maybe there are too deeply nested elements
#show heading: it => heading[it]
$ #heading[hi] $

--- recursion-show-math-realize-indirect paged ---
// This wasn't handled before due to the indirection of the rendered math
// element (i.e. `math.cancel`) leaving us solely in the math IR.
#show math.equation: it => {
  // Found while halfway through writing an actual show rule.
  show rect: it
  it
}
// Error: 10-20 maximum show rule depth exceeded
// Hint: 10-20 maybe a show rule matches its own output
// Hint: 10-20 maybe there are too deeply nested elements
$ cancel(std.rect()) $

--- recursion-mutual-markup eval ---
// Function definitions that directly follow each other can call each other.
#let is-even(n) = if n == 0 { true } else { is-odd(n - 1) }
#let is-odd(n) = if n == 0 { false } else { is-even(n - 1) }
#test(is-even(10), true)
#test(is-odd(7), true)
#test(is-even(7), false)

--- recursion-mutual-code eval ---
#{
  let ping(n) = if n == 0 { "ping" } else { pong(n - 1) }
  let pong(n) = if n == 0 { "pong" } else { ping(n - 1) }
  test(ping(3), "pong")
  test(pong(4), "pong")
}

--- recursion-mutual-parbreak eval ---
// Blank lines and comments do not end a group.
#let first() = second()

// A comment.
#let second() = 2
#test(first(), 2)

--- recursion-mutual-three eval ---
// A later function that calls an earlier one reaches the whole group.
#let a(n) = if n == 0 { "a" } else { c(n - 1) }
#let b(n) = a(n)
#let c(n) = b(n)
#test(b(5), "a")
#test(c(2), "a")

--- recursion-mutual-nested-closure eval ---
// Closures and context inside a member see the group.
#let outer(n) = (() => inner(n))()
#let inner(n) = if n == 0 { "done" } else { outer(n - 1) }
#test(outer(3), "done")

--- recursion-mutual-captures eval ---
// Each function captures its environment where it is defined.
#let x = 1
#let get-x() = x + get-y()
#let get-y() = x * 10
#let x = 100
#test(get-x(), 11)

--- recursion-mutual-keeps-existing eval ---
// A name that was already defined keeps its meaning.
#let greet() = "outer"
#let call() = greet()
#let greet() = "inner"
#test(call(), "outer")

--- recursion-mutual-keeps-std eval ---
// So does a name from the standard library.
#let shout(body) = upper(body)
#let upper(body) = "shadowed"
#test(shout("hi"), "HI")
#test(upper("hi"), "shadowed")

--- recursion-mutual-duplicate-ends-group eval ---
// A second definition of a name starts a new group.
#let f() = "first"
#let g() = f()
#let f() = g() + " second"
#test(f(), "first second")

--- recursion-mutual-equality eval ---
// The bindings and values taken from them agree.
#let is-even(n) = if n == 0 { true } else { is-odd(n - 1) }
#let is-odd(n) = if n == 0 { false } else { is-even(n - 1) }
#let funcs = (is-even, is-odd)
#test(funcs.at(0), is-even)
#test(funcs.at(1)(3), true)
#test(repr(is-even), "is-even")

--- recursion-mutual-import eval ---
#import "modules/parity.typ": is-even, is-odd
#test(is-even(4), true)
#test(is-odd(4), false)

--- recursion-mutual-interrupted eval ---
// Another statement ends the group.
// Error: 45-51 unknown variable `is-odd`
// Hint: 45-51 if you meant to use subtraction, try adding spaces around the minus sign: `is - odd`
// Hint: 45-51 `is-odd` is only defined later, on line 4
// Hint: 45-51 function definitions that directly follow each other can call each other
#let is-even(n) = if n == 0 { true } else { is-odd(n - 1) }
#let x = 1
#let is-odd(n) = if n == 0 { false } else { is-even(n - 1) }
#is-even(1)

--- recursion-mutual-call-before-definition eval ---
// Error: 2-7 unknown variable `later`
// Hint: 2-7 `later` is only defined later, on line 2
#later()
#let later() = 1

--- recursion-mutual-default eval ---
// Defaults are evaluated where a function is defined.
// Error: 20-24 unknown variable `next`
// Hint: 20-24 `next` is only defined later, on line 3
#let first(value = next) = value
#let next() = 1

--- recursion-unknown-variable eval ---
// A name that is defined nowhere gets no extra hint.
// Error: 18-25 unknown variable `nowhere`
#let missing() = nowhere
#missing()

--- recursion-mutual-context paged ---
// Context expressions inside a function see the group, too.
#let shown() = context later()
#let later() = [Shown through context]
#shown()
