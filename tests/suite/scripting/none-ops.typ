// Test the none operators `??`, `?.`, and `T?`.

--- none-ops-markup paged ---
#let config = (title: "Report", author: none, page: (margin: 2cm))
#let missing = none

#(config?.title ?? "Untitled") by #(config.author ?? "anonymous")

Margin: #config?.page?.margin, gutter: #(config?.page?.gutter ?? 1cm)

Nothing: [#missing?.title] and [#missing?.title.len()]

Text after a hash: #config.title\?.x, a soft-?hyphen, and a link
https://example.com/?q=1&lang=de?

--- none-ops-coalesce eval ---
#test(none ?? 1, 1)
#test(0 ?? 1, 0)
#test(false ?? true, false)
#test("" ?? "x", "")
#test(auto ?? 1, auto)
#test(none ?? none, none)
#test(none ?? none ?? 3, 3)
#test(1 ?? none ?? 3, 1)

--- none-ops-coalesce-lazy eval ---
#test(1 ?? panic("evaluated"), 1)
#test("" ?? panic("evaluated"), "")
#{
  let calls = ()
  let x = none ?? { calls.push(1); 2 }
  let y = 3 ?? { calls.push(2); 4 }
  test((x, y, calls), (2, 3, (1,)))
}

--- none-ops-coalesce-associativity eval ---
// Right-associative: the rest of the chain is only evaluated when needed.
#test(none ?? (none ?? 2), 2)
#test(1 ?? panic("a") ?? panic("b"), 1)
#test(none ?? 2 ?? panic("b"), 2)

--- none-ops-coalesce-precedence eval ---
// Looser than `or`, `and`, and comparisons, tighter than assignments.
#test(1 ?? false or true, 1)
#test(1 ?? true and false, 1)
#test(1 ?? 2 == 3, 1)
#test(none == none ?? 5, true)
#test(none ?? 1 + 2, 3)
#test(2 * 3 ?? 0, 6)
#test(not none == none ?? 7, false)
#test(none in (1, none) ?? false, true)
#test(5 is int ?? false, true)
#{
  let x = 1
  x = none ?? 4
  test(x, 4)
  x += none ?? 2
  test(x, 6)
}

--- none-ops-coalesce-precedence-or eval ---
// Error: 7-20 cannot apply 'or' to boolean and none
#test(false or none ?? 3, 3)

--- none-ops-coalesce-missing-rhs eval ---
// Error: 8 expected expression
#{ 1 ?? }

--- none-ops-optional-none eval ---
#let n = none
#test(n?.x, none)
#test(n?.x.y.z, none)
#test(n?.len(), none)
#test(n?.x.len().y, none)
#test(n?.at(0), none)
#test(none?.x, none)

--- none-ops-optional-value eval ---
#let d = (a: 1, b: (c: (2, 3)), f: x => x + 1)
#test(d?.a, 1)
#test(d?.b.c, (2, 3))
#test(d?.b?.c.len(), 2)
#test(d?.b.c.at(1), 3)
#test(d?.keys(), ("a", "b", "f"))
#test("ab"?.len(), 2)
#test((1, 2)?.map(x => x * 2), (2, 4))
#test((d.f)(1), 2)

--- none-ops-optional-dict-missing eval ---
// A dictionary without the key yields none and skips the rest of the chain.
#let d = (a: 1, nested: (x: none))
#test(d?.zz, none)
#test(d?.zz.yy.len(), none)
#test(d?.nested?.y, none)
#test(d?.nested.x, none)
#test(d?.zz ?? "default", "default")
#test(d.nested?.x ?? "fallback", "fallback")

--- none-ops-optional-args-lazy eval ---
#let n = none
#test(n?.at(panic("evaluated")), none)
#test(n?.x.at(panic("a"), default: panic("b")), none)
#test(n?.f(panic("evaluated")), none)
#test(n?.f(1)(panic("evaluated")), none)
#{
  let calls = ()
  test((1, 2)?.at({ calls.push(1); 0 }), 1)
  test(calls, (1,))
}

--- none-ops-optional-chain-without-question eval ---
// Only `?.` short-circuits; a later `.` on none still fails.
#let d = (b: none)
// Error: 17-18 cannot access fields on type none
#{ let _ = d?.b.c }

--- none-ops-optional-parenthesized eval ---
// Parentheses end the chain that short-circuits.
// Error: 22-23 cannot access fields on type none
#{ let _ = (none?.x).y }

--- none-ops-optional-content-missing-field eval ---
// Missing fields on other values than dictionaries keep their errors.
// Error: 17-20 text does not have field "foo"
#{ let _ = [a]?.foo }

--- none-ops-optional-int-missing-field eval ---
// Error: 15-16 cannot access fields on type integer
#{ let _ = 1?.x }

--- none-ops-optional-module-missing-field eval ---
// Error: 18-23 module `calc` does not contain `nopes`
#{ let _ = calc?.nopes }

--- none-ops-optional-type-missing-method eval ---
// Error: 12-22 type string has no method `nopes`
#{ let _ = "a"?.nopes() }

--- none-ops-optional-mutate eval ---
#let arr = none
#arr?.push(1)
#test(arr, none)

#let list = (1,)
#list?.push(2)
#test(list, (1, 2))

#let d = (items: (1,), empty: none)
#d?.items.push(2)
#d?.missing.push(3)
#d.empty?.push(4)
#d?.items?.push(5)
#test(d, (items: (1, 2, 5), empty: none))
#test(d?.missing?.pop(), none)

#arr?.push(panic("evaluated"))
#d?.missing.push(panic("evaluated"))
#d.empty?.insert(0, panic("evaluated"))
#d?.items.insert(0, 0)
#test(d.items, (0, 1, 2, 5))

--- none-ops-optional-mutate-accessor eval ---
#let rows = ((1,), none)
#rows.at(0)?.push(2)
#rows.at(1)?.push(3)
#test(rows, ((1, 2), none))
#let n = none
#n?.at(0).push(panic("evaluated"))
#n?.first().push(1)
#test(n, none)

--- none-ops-optional-assign eval ---
#let d = (a: 1)
// Error: 3-7 cannot assign through an optional access
// Hint: 3-7 use `.` instead of `?.` to assign to a field
#(d?.a = 2)

--- none-ops-optional-assign-none eval ---
#let n = none
// Error: 4-8 cannot assign through an optional access
// Hint: 4-8 use `.` instead of `?.` to assign to a field
#{ n?.a += 2 }

--- none-ops-optional-assign-nested eval ---
#let d = (a: (b: 1))
// Error: 4-8 cannot assign through an optional access
// Hint: 4-8 use `.` instead of `?.` to assign to a field
#{ d?.a.b = 2 }

--- none-ops-optional-is eval ---
// `?.` and `??` combine with `is`.
#let d = (a: (b: 2))
#test(if (d?.a?.b,) is (x is int,) { x } else { 0 }, 2)
#test(if (d?.z?.b,) is (x is int,) { x } else { 0 }, 0)
#test(if d?.a is (b: b) { b } else { 0 }, 2)
#test(if d?.z is (b: b) { b } else { 0 }, 0)
#test(if (d?.z?.b ?? 7,) is (x is int,) { x }, 7)

--- none-ops-optional-markup paged ---
#let d = (title: "T")
#let n = none
// A `?.` after a hash continues the expression like `.`; `?` and `??` don't.
#d?.title, #n?.title, #d.title?, #d.title??, #d.title?.
#d.title\?.title (#d.title)?.x

--- none-ops-optional-markup-call paged ---
#let n = none
[#n?.len()] [#n?.at(panic("no"))]

--- none-ops-optional-markup-missing-field eval ---
#let d = (title: "T")
// Error: 11-12 cannot access fields on type string
#d.title?.x

--- none-ops-optional-lexing eval ---
// A `?.` before a digit is `?` and a float.
// Error: 5-6 unexpected question mark
// Hint: 5-6 a question mark makes a type optional only in type hints and after `is`, like `int?`
#{ 1?.5 }

--- none-ops-stray-question eval ---
// Error: 5-6 unexpected question mark
// Hint: 5-6 a question mark makes a type optional only in type hints and after `is`, like `int?`
#{ x? }

--- none-ops-stray-question-space eval ---
// Error: 13-14 unexpected question mark
// Hint: 13-14 there may not be any spaces before the question mark
#{ 1 is int ? }

--- none-ops-hash-question eval ---
// Error: 2-3 the character `?` is not valid in code
// Hint: 2-3 the preceding hash is causing this to parse in code mode
// Hint: 2-3 try escaping the preceding hash: `\#`
#?

--- none-ops-optional-type-is eval ---
#test(1 is int?, true)
#test(none is int?, true)
#test("a" is int?, false)
#test("a" is not int?, true)
#test(1.5 is int? | float, true)
#test("a" is int? | float, false)
#test(none is (int | float)?, true)
#test(none is (int? | float), true)
#test(2pt is length?, true)

--- none-ops-optional-type-precedence eval ---
#test(none is int? or false, true)
#test(1 is int? and 2 is str?, false)
#test(none is int? ?? 5, true)
#test(not 1 is str?, true)

--- none-ops-optional-type-let eval ---
#let x: int? = none
#test(x, none)
#let y: int? = 2
#test(y, 2)
#let z: float? = 1
#test(z, 1.0)

--- none-ops-optional-type-let-error eval ---
// Error: 16-19 expected integer or none, found string
#let x: int? = "s"

--- none-ops-optional-type-params eval ---
#let f(_ x: int?) = x
#test(f(none), none)
#test(f(1), 1)
#let g(x: str? = none) = x
#test(g(), none)
#test(g(x: "a"), "a")
#let h = (_ x: int?) => x ?? 0
#test(h(none), 0)
#test(h(3), 3)
#let s(..xs: int?) = xs.pos()
#test(s(1, none, 2), (1, none, 2))

--- none-ops-optional-type-params-error eval ---
#let f(_ x: int?) = x
// Error: 4-7 expected integer or none, found string
#f("a")

--- none-ops-optional-type-named-error eval ---
#let g(x: str? = none) = x
// Error: 7-8 expected string or none, found integer
#g(x: 1)

--- none-ops-optional-type-default-error eval ---
// Error: 18-19 expected string or none, found integer
#let g(x: str? = 1) = x

--- none-ops-optional-type-custom eval ---
#type box(_ fill: color?, stroke: length? = none) {
  let filled(b) = b.fill != none
}
#test(box(none).fill, none)
#test(box(red).fill, red)
#test(box(none).filled(), false)
#test(box(red, stroke: 1pt).filled(), true)

--- none-ops-optional-type-custom-error eval ---
#type box(_ fill: color?, stroke: length? = none)
// Error: 6-7 expected color or none, found integer
#box(1)

--- none-ops-optional-type-match eval ---
#let kind(v) = match v {
  n is int? => "int or none",
  s is str => "str",
  _ => "other",
}
#test(kind(1), "int or none")
#test(kind(none), "int or none")
#test(kind("a"), "str")
#test(kind(1.5), "other")
#let alt(v) = match v {
  x is int? | x is float => "num",
  _ => "other",
}
#test(alt(none), "num")
#test(alt(2.5), "num")
#test(alt("a"), "other")

--- none-ops-optional-type-is-condition eval ---
#test(if none is int? { "yes" } else { "no" }, "yes")
#test(if (3,) is (n is int?,) { n } else { 0 }, 3)
#test(if ("a",) is (n is int?,) { n } else { 0 }, 0)
#let items = (1, none, "x")
#let seen = ()
#let i = 0
#while (items.at(i, default: 0.5),) is (v is int?,) {
  seen.push(v)
  i += 1
}
#test(seen, (1, none))

--- none-ops-optional-type-not-in-expressions eval ---
// Error: 13-14 unexpected question mark
// Hint: 13-14 a question mark makes a type optional only in type hints and after `is`, like `int?`
#let x = int?

--- none-ops-optional-type-not-in-args eval ---
// Error: 24-25 unexpected question mark
// Hint: 24-25 a question mark makes a type optional only in type hints and after `is`, like `int?`
#test(1 is array.at(int?), false)
