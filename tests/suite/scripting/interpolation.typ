// Test string interpolation.

--- interpolation-basic eval ---
#let n = 3
#test("\(n)rd", "3rd")
#test("total: \(n * 2) items", "total: 6 items")
#test("\(n)", "3")
#test("\(n)\(n)", "33")
#test("a\(n)b\(n)c", "a3b3c")
#test("\( n )", "3")
#test("no interpolation", "no interpolation")

--- interpolation-conversion eval ---
#test("\(1.5) \(-2) \(2 / 4) \(decimal("1.50")) \(version(1, 2))", "1.5 −2 0.5 1.50 1.2")
#test("\("str") \(<label>) \(int)", "str label integer")

--- interpolation-expressions eval ---
#let months = ("Jan", "Feb", "Mar")
#let f(a, b) = (a, b).len()
#test("\(months.at(1)).", "Feb.")
#test("call \(f(1, (1, 2)) + (1, 2, 3).len())", "call 5")
#test("\(if true { "yes" } else { "no" })", "yes")
#test("\({ let x = 2; x * x })", "4")
#test("\(f(1, 2) + 1) \(str(f(1, 2)))", "3 2")

--- interpolation-nested eval ---
#let n = 3
#test("nested \("inner \(n)")", "nested inner 3")
#test("\("a\("b\("c\(n)")")")", "abc3")
#test("\("(")", "(")
#test("\(")" + "x")", ")x")
#test("\((1 + 2) * (3))", "9")

--- interpolation-escapes eval ---
#let n = 3
#test("\\(n)", "\\(n)")
#test("\\\(n)", "\\3")
#test("\"\(n)\"", "\"3\"")
#test("\n\(n)\t", "\n3\t")
#test("\u{41}\(n)\u{42}", "A3B")
#test("a\(n)\"", "a3\"")

--- interpolation-dict-key eval ---
#let k = "b"
#let d = ("a1": 1, "b\(1)": 2)
#test(d.at("b1"), 2)
#test(d.at("a\(1)"), 1)

--- interpolation-closure-capture eval ---
#let n = 5
#let f() = "n is \(n)"
#let g = () => "\(n + 1)"
#let n = 7
#test(f(), "n is 5")
#test(g(), "6")
#let make(x) = () => "x=\(x)"
#test(make(9)(), "x=9")

--- interpolation-none eval ---
#let x = none
// Error: 7-8 cannot interpolate none into a string
// Hint: 7-8 use `??` to provide a fallback, as in `\(x ?? "")`
#"a \(x)"
#test("a \(x ?? "")", "a ")

--- interpolation-content eval ---
// Error: 7-11 cannot interpolate content into a string
#"a \([hi])"

--- interpolation-array eval ---
// Error: 7-13 cannot interpolate array into a string
#"a \((1, 2))"

--- interpolation-unclosed eval ---
// Error: 2-7 unclosed string interpolation
#"a \(b"

--- interpolation-unclosed-string eval ---
// Error: 1:2-4:1 unclosed string
#"a \(1)


--- interpolation-unclosed-eof eval ---
// Error: 2-3 unclosed delimiter
// Error: 4-7 unclosed string interpolation
// Error: 1:11-3:1 unclosed string
#{ "\(1 + "

--- interpolation-too-deep eval ---
// Error: 50-53 string interpolations are nested too deeply
// Error: 53-56 string interpolations are nested too deeply
#"\("\("\("\("\("\("\("\("\("\("\("\("\("\("\("\("\("\(1)")")")")")")")")")")")")")")")")")")"

--- interpolation-markup eval ---
#let n = 2
#test(repr([a#"b\(n)"c]), repr([a#"b2"c]))

--- interpolation-import-path eval ---
#let name = "module"
#import "\(name).typ" as m
#test(m.b, 1)

--- interpolation-edition-typst eval ---
// @edition typst
#let x = 1
#test("\(x)", "\\(x)")
#test("a\(x)b", "a\\(x)b")
