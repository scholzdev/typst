// SKIP
#private let helper(x) = x * 2
#let double(x) = helper(x)
#private let secret = "hidden"
#let shown = secret + "!"
#private let (pa, pb) = (1, 2)
#private let type token(text is str)
#private let enum color(red, green)
#let make() = token("t")

// Mutually recursive functions keep their visibility when grouped.
#private let even(n) = if n == 0 { true } else { odd(n - 1) }
#let odd(n) = if n == 0 { false } else { even(n - 1) }
