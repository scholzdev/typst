// Test the math variable element.

--- math-var-wraps-letters eval ---
// Letters are wrapped, numbers, operators and strings are not.
#test(repr($x$.body), "var(body: [x])")
#test(repr($1$.body), "[1]")
#test(repr($+$.body), "[+]")
#test(repr($"x"$.body), "[x]")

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
