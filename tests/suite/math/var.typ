// Test the math variable element.

--- math-var-wraps-letters eval ---
// Letters are wrapped, numbers, operators and strings are not.
#test(repr($x$.body), "var(body: [x])")
#test(repr($1$.body), "[1]")
#test(repr($+$.body), "[+]")
#test(repr($"x"$.body), "[x]")
// Single-letter symbols are wrapped, operators and other symbols are not.
#test(repr($alpha$.body), "var(body: [α])")
#test(repr($Gamma$.body), "var(body: [Γ])")
#test(repr($sum$.body), "[∑]")
#test(repr($arrow.r$.body), "[→]")

--- math-var-outside-math eval ---
// Outside of math, a variable is its body.
#test(repr(math.var[x]), "var(body: [x])")

--- math-var-show-set paged ---
// A show-set rule sets the font of variables only.
#set page(width: auto)
#show math.var: set text(font: "Libertinus Serif")
$ "sum" sum_i x_i = a + b $

--- math-var-show-set-text-font paged ---
// Variables and text can have different fonts.
#set page(width: auto)
#set text(font: "Libertinus Serif")
#set math.equation(text-font: auto, numbering: "(1)")
#show math.var: set text(font: "Libertinus Math")
$ "profit" = sum_i x_i quad "if" #[margin] > 0 $

--- math-var-long-name paged ---
// A long name behaves as one variable.
#set page(width: auto)
#show math.var: set text(fill: blue)
$ x + var("speed") + sin(y) $

--- math-var-show-rule paged ---
// A show rule can replace variables.
#set page(width: auto)
#show math.var.where(body: $z$.body.body): it => math.cal(it)
$ x + z $

--- math-var-in-box paged ---
// A variable in a box in math is plain text.
#set page(width: auto)
$ std.box(x) $

--- math-var-typst-edition-plain-letters eval ---
// @edition typst
// The typst edition does not wrap letters, but `math.var` still exists.
#test(repr($x$.body), "[x]")
#test(repr($x + y$.body), "sequence([x], [ ], [+], [ ], [y])")
#test(repr($var("x")$.body), "var(body: [x])")
#let args(..body) = body
// Error: 2-51 Assertion failed: "\"arguments([a])\"" != "arguments([a])"
#test(repr($args(a)$.body.text), "arguments([a])")

--- math-var-typst-edition-show-rule paged ---
// @edition typst
// An explicit variable can still be styled.
#set page(width: auto)
#show math.var: set text(fill: blue)
$ x + var("y") $
