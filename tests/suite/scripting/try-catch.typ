// Test `try` and `catch`.

--- try-catch-markup paged ---
#let data = (title: "Report")

#try [Title: #data.title] catch [No title]

#try [Year: #data.year] catch e [Missing year (#e.message)]

#try { assert(1 > 2, message: "too small") } catch e [Error: #e.message]

#try [#panic("boom")] catch [caught]

--- try-catch-success eval ---
#test(try { 1 + 2 } catch { 0 }, 3)
#test(try { "a" } catch e { e.message }, "a")
#test(try {} catch { 1 }, none)
#let x = try { (1, 2) } catch { () }
#test(x, (1, 2))

--- try-catch-caught eval ---
#test(try { panic("boom") } catch { "caught" }, "caught")
#test(try { panic("boom") } catch e { e.message }, "panicked with: boom")
#test(
  try { assert(1 > 2, message: "too small") } catch e { e.message },
  "assertion failed: too small",
)
#test(try { assert.eq(1, 2) } catch { "caught" }, "caught")
#test(try { "a" + 1 } catch e { e.message }, "cannot add string and integer")
#test(try { int("abc") } catch { 0 }, 0)
#test(try { (1, 2).at(5) } catch { "out of bounds" }, "out of bounds")
#test(try { unknown-variable } catch e { e.message }, "unknown variable `unknown-variable`")

--- try-catch-missing-file eval ---
#test(try { json("/assets/data/missing.json") } catch { (:) }, (:))
#test(
  try { read("/assets/data/missing.txt") } catch e { e.message.starts-with("file not found") },
  true,
)

--- try-catch-without-name eval ---
#let n = try { int("x") } catch { -1 }
#test(n, -1)

--- try-catch-error-value eval ---
#let e = try { panic("boom") } catch e { e }
#test(type(e), dictionary)
#test(e.keys(), ("message", "hints", "errors"))
#test(e.message, "panicked with: boom")
#test(e.hints, ())
#test(e.errors, ((message: "panicked with: boom", hints: ()),))

--- try-catch-error-hints eval ---
#let e = try { ([a], [b]).sorted() } catch e { e }
#test(e.message, "cannot compare content and content")
#test(e.hints, ("consider choosing a `key` or defining the comparison with `by`",))
#test(e.errors.first().hints, e.hints)

--- try-catch-multiple-errors eval ---
#let e = try { eval("{ let = 1 } + )") } catch e { e }
#test(e.message, "expected pattern")
#test(e.errors.len(), 3)
#test(e.errors.map(e => e.message), (
  "expected pattern",
  "expected expression",
  "unexpected closing paren",
))
#test(e.errors.first(), (message: e.message, hints: e.hints))

--- try-catch-content-blocks eval ---
#test(try [a] catch [b], [a])
#test(try [#panic()] catch [b], [b])
#test(try { 1 } catch [b], 1)
#test(try [#panic()] catch { "s" }, "s")
#test(try { panic() } catch e [#e.message], [panicked])

--- try-catch-nested eval ---
#let r = try {
  try { panic("inner") } catch e { "handled " + e.message }
} catch { "outer" }
#test(r, "handled panicked with: inner")

#let r = try {
  try { panic("inner") } catch { panic("again") }
} catch e { e.message }
#test(r, "panicked with: again")

--- try-catch-rethrow eval ---
#let r = try {
  try { panic("a") } catch e { panic(e.message) }
} catch e { e.message }
#test(r, "panicked with: panicked with: a")

--- try-catch-rethrow-uncaught eval ---
// Error: 31-47 panicked with: panicked with: a
#try { panic("a") } catch e { panic(e.message) }

--- try-catch-error-in-catch eval ---
// Error: 26-33 cannot add integer and string
#try { panic() } catch { 1 + "a" }

--- try-catch-catch-name-scope eval ---
#let e = "outer"
#test(try { panic() } catch e { type(e) }, dictionary)
#test(e, "outer")

--- try-catch-catch-name-not-visible-after eval ---
#try { panic() } catch err {}
// Error: 2-5 unknown variable `err`
#err

--- try-catch-catch-name-not-visible-in-try eval ---
#test(try { err } catch err { err.message }, "unknown variable `err`")

--- try-catch-break-continue eval ---
#let out = ()
#for i in range(6) {
  try {
    if i == 1 { continue }
    if i == 4 { break }
    out.push(i)
  } catch { out.push(-1) }
}
#test(out, (0, 2, 3))

#let out = ()
#for i in range(3) {
  try { if i == 1 { panic() }; out.push(i) } catch { out.push(-1) }
}
#test(out, (0, -1, 2))

#let i = 0
#while true {
  i += 1
  try { if i == 3 { break } } catch {}
}
#test(i, 3)

--- try-catch-return eval ---
#let f(x) = {
  try { if x > 2 { return "big" }; "small" } catch { "error" }
}
#test(f(1), "small")
#test(f(3), "big")

#let g() = {
  try { panic() } catch { return "from catch" }
  "after"
}
#test(g(), "from catch")

#let h() = {
  let r = try { return "early" } catch { "error" }
  "after " + r
}
#test(h(), "early")

--- try-catch-flow-reset eval ---
// A return whose value is joined with a failing expression never takes effect.
#let f() = {
  let r = try { (return 1) + panic() } catch { 2 }
  r + 1
}
#test(f(), 3)

--- try-catch-scope-cleanup eval ---
#let x = 1
#let r = try {
  let x = 2
  let y = 3
  { { let z = 4; panic() } }
} catch { x }
#test(r, 1)
#let after = x + 1
#test(after, 2)

--- try-catch-scope-cleanup-not-visible eval ---
#try { let y = 3; panic() } catch {}
// Error: 2-3 unknown variable `y`
#y

--- try-catch-scope-cleanup-loop eval ---
#let out = ()
#for i in range(3) {
  try {
    for j in range(3) { let k = j; if j == 1 { panic() } }
  } catch { out.push(i) }
}
#test(out, (0, 1, 2))

--- try-catch-mutations-kept eval ---
#let n = 0
#let log = ()
#try {
  n += 1
  log.push("before")
  panic()
  log.push("after")
} catch {}
#test(n, 1)
#test(log, ("before",))

--- try-catch-warnings-kept eval ---
// Warning: 8-28 careful here
#try { warn("careful here"); panic() } catch {}

--- try-catch-memoized eval ---
// The same failing call is caught every time, also when its result is cached.
#let check(x) = if x < 0 { panic("negative") } else { x }
#let safe(x) = try { check(x) } catch e { e.message }
#test(safe(1), 1)
#test(safe(-1), "panicked with: negative")
#test(safe(-1), "panicked with: negative")
#test(try { check(-1) } catch { 0 }, 0)
#test(try { check(-1) } catch { 0 }, 0)
#test(range(3).map(_ => safe(-2)), ("panicked with: negative",) * 3)

--- try-catch-recursion-limit eval ---
// Error: 21-31 maximum function call depth exceeded
#let rec(n) = try { rec(n + 1) } catch { n }
#rec(0)

--- try-catch-loop-limit eval ---
#let i = 0
// Error: 8-31 loop seems to be infinite
#try { while i >= 0 { i += 1 } } catch { "caught" }

--- try-catch-cyclic-import eval ---
// Error: 15-32 cyclic import
#try { import "./try-catch.typ" } catch {}

--- try-catch-show-rule-depth paged ---
// Layout inside the try block still stops at the maximum show rule depth.
// Error: 45-48 maximum show rule depth exceeded
// Hint: 45-48 maybe a show rule matches its own output
// Hint: 45-48 maybe there are too deeply nested elements
#context try { measure[#show math.equation: $x$; $x$] } catch { "caught" }

--- try-catch-context-not-caught paged ---
// Errors in `context` happen during layout, after `try` is done.
// Error: 16-29 panicked with: late
#try [#context panic("late")] catch [caught]

--- try-catch-show-rule-not-caught paged ---
// Show rules run during layout, after `try` is done.
// Error: 24-37 panicked with: show
#try [#show "a": it => panic("show"); a] catch [caught]

--- try-catch-code-newline eval ---
#let r = {
  try { panic() }
  catch { "caught" }
}
#test(r, "caught")

--- try-catch-try-as-identifier eval ---
#let try = 1
#test(try, 1)
#test(try + 1, 2)
#let try(x) = x
#test(try[a], [a])
#test(try("b"), "b")
#let catch = 2
#test(catch, 2)
#test(try { catch } catch { 0 }, 2)

--- try-catch-missing-catch eval ---
// Error: 9 expected keyword `catch`
// Hint: 9 a `try` block must be followed by `catch` and a block that handles its errors
#try {1}

--- try-catch-missing-catch-code eval ---
// Error: 13 expected keyword `catch`
// Hint: 13 a `try` block must be followed by `catch` and a block that handles its errors
#{ try { 1 } }

--- try-catch-catch-on-next-line-in-markup eval ---
// Error: 9 expected keyword `catch`
// Hint: 9 a `try` block must be followed by `catch` and a block that handles its errors
#try {1}
catch {2}

--- try-catch-missing-catch-block eval ---
// Error: 19 expected block
#{ try { 1 } catch }

// Error: 21 expected block
#{ try { 1 } catch e }

--- try-catch-missing-try-block eval ---
// Error: 7 expected block
#{ try catch { 1 } }

--- try-catch-keyword-name eval ---
// Error: 20-22 expected identifier, found keyword `if`
// Hint: 20-22 keyword `if` is not allowed as an identifier; try `if_` instead
#{ try { 1 } catch if { 2 } }
