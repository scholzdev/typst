// SKIP
#let type point(x is int, y is int) = {
  let zero = point(0, 0)
}

#let origin = point.zero

#let type tagged(body, tag is str: "a")

#let enum level(low, high)
