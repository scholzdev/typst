// Test custom types defined with `let type`.

--- custom-type-basic eval ---
#let type point(x is int | float, y is int | float)
#let a = point(1, 2)
#test(a.x, 1)
#test(a.y, 2)
#test(repr(a), "point(x: 1, y: 2)")
#test(repr(point), "point")
#test(type(point), type)
#test(type(a), point)
#test(a.func(), point)
#test(a.fields(), (x: 1, y: 2))
#test(a.has("x"), true)
#test(a.has("z"), false)
#test(a.at("z", default: 0), 0)

--- custom-type-equality eval ---
#let type point(x, y)
#test(point(1, 2), point(1, 2))
#test(point(1, 2) == point(1, 3), false)
#test(point(1, 2) == [point(x: 1, y: 2)], false)

--- custom-type-is eval ---
#let type point(x, y)
#let type pair(a, b)
#test(point(1, 2) is point, true)
#test(point(1, 2) is pair, false)
#test(point(1, 2) is content, true)
#test(point(1, 2) is point | none, true)
#test(1 is point, false)
#test([a] is point, false)

--- custom-type-named-fields eval ---
#let type callout(body, kind is "info" | "warning": "info")
#let c = callout[Hi]
#test(c.body, [Hi])
#test(c.has("kind"), false)
#test(repr(c), "callout(body: [Hi])")
#test(callout(kind: "warning")[Hi].kind, "warning")

--- custom-type-unset-field eval ---
#let type callout(body, kind: "info")
// Error: 14-18 field "kind" in callout is not known at this point
#callout[Hi].kind

--- custom-type-unknown-field eval ---
#let type point(x, y)
// Error: 14-15 point does not have field "z"
#point(1, 2).z

--- custom-type-hint-mismatch eval ---
#let type point(x is int, y is int)
// Error: 11-14 expected integer, found string
#point(1, "a")

--- custom-type-hint-convert eval ---
#let type scaled(factor is float)
#test(scaled(2).factor, 2.0)
#test(type(scaled(2).factor), float)

--- custom-type-default-hint-mismatch eval ---
// Error: 34-35 expected length, found integer
// Hint: 34-35 a length needs a unit - did you mean 5pt?
#let type spaced(size is length: 5)

--- custom-type-missing-field eval ---
#let type point(x, y)
// Error: 2-10 missing argument: y
#point(1)

--- custom-type-unexpected-argument eval ---
#let type point(x, y)
// Error: 14-15 unexpected argument
#point(1, 2, 3)

--- custom-type-named-not-positional eval ---
#let type callout(body, kind: "info")
// Error: 15-24 unexpected argument
#callout([a], "warning")

--- custom-type-methods eval ---
#let type point(x, y) = {
  let zero = point(0, 0)
  let add(a, b) = point(a.x + b.x, a.y + b.y)
  let norm(p) = calc.sqrt(p.x * p.x + p.y * p.y)
}

#let a = point(3, 4)
#test(point.zero, point(0, 0))
#test(a.add(point.zero), a)
#test(point.add(a, a), point(6, 8))
#test(a.norm(), 5.0)
#test(a.func(), point)
#test(a.fields(), (x: 3, y: 4))

--- custom-type-method-unknown eval ---
#let type point(x, y)
// Error: 2-17 type point has no method `add`
#point(1, 2).add(point(1, 2))

--- custom-type-scope-unknown eval ---
#let type point(x, y)
// Error: 8-12 type point does not contain field `zero`
#point.zero

--- custom-type-name-not-in-scope eval ---
#let type point(x, y) = {
  let me = point
}
#test(point.me, point)
// Error: 8-13 type point does not contain field `point`
#point.point

--- custom-type-body-value eval ---
// Error: 27-32 the body of a type can only define bindings and a default show rule
// Hint: 27-32 this expression produces a value of type integer
#let type point(x, y) = { 1 + 2 }

--- custom-type-body-two-show-rules eval ---
#let type point(x, y) = {
  show: it => [A]
  // Error: 3-18 a type can only have one default show rule
  show: it => [B]
}

--- custom-type-body-show-not-function eval ---
// Error: 33-36 the default show rule of a type must be a function
// Hint: 33-36 try `show: it => ..`
#let type point(x, y) = { show: [A] }

--- custom-type-sink eval ---
// Error: 20-26 a type cannot have an argument sink
#let type point(x, ..rest)

--- custom-type-destructuring eval ---
// Error: 17-23 expected a field name
#let type point((a, b))

--- custom-type-identity eval ---
// Evaluating the same definition twice yields the same type.
#let make() = {
  let type point(x, y)
  point
}
#test(make(), make())
#test(make()(1, 2), make()(1, 2))

--- custom-type-identity-captures eval ---
// A definition with different captured values yields different types.
#let make(default) = {
  let type point(x, y: default)
  point
}
#test(make(1) == make(1), true)
#test(make(1) == make(2), false)

--- custom-type-distinct-definitions eval ---
#let type a(x)
#let type b(x)
#test(a == b, false)
#test(a(1) == b(1), false)

--- custom-type-in-closure eval ---
// The body of a type may capture variables of an enclosing function.
#let make(offset) = {
  let type shifted(x) = {
    let value(s) = s.x + offset
  }
  shifted(1).value()
}
#test(make(2), 3)

--- custom-type-recursive-field eval ---
#let type point(x, y)
#let type line(start is point, end is point)
#let l = line(point(0, 0), point(1, 1))
#test(l.end.x, 1)

--- custom-type-recursive-field-mismatch eval ---
#let type point(x, y)
#let type line(start is point, end is point)
// Error: 7-8 expected point, found integer
#line(1, point(1, 1))

--- custom-type-import eval ---
#import "modules/types.typ": point, origin
#test(origin, point(0, 0))
#test(origin is point, true)
#test(point.zero, origin)

--- custom-type-shadow-name eval ---
// `type` is not a keyword: these still mean what they meant before.
#let type = 1
#test(type, 1)

--- custom-type-closure-named-type eval ---
#let type(x) = x + 1
#test(type(1), 2)

--- custom-type-default-repr paged ---
#let type point(x, y)
#point(1, 2)

--- custom-type-default-show paged ---
#let type badge(body, fill: aqua) = {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}
#badge[A] #badge(fill: yellow)[B]

--- custom-type-show-context paged ---
// The default show rule runs with context.
#let type here-marker(name) = {
  show: it => [#it.name on page #here().page()]
}
#here-marker("A")

--- custom-type-body-field-name eval ---
#let type point(x, y) = {
  // Error: 7-8 a binding in the body of a type cannot have the name of a field
  // Hint: 7-8 x is a field of point
  let x = 1
}

--- custom-type-too-many-fields eval ---
// Error: 1430-1434 a type can have at most 254 fields
#let type wide(f0, f1, f2, f3, f4, f5, f6, f7, f8, f9, f10, f11, f12, f13, f14, f15, f16, f17, f18, f19, f20, f21, f22, f23, f24, f25, f26, f27, f28, f29, f30, f31, f32, f33, f34, f35, f36, f37, f38, f39, f40, f41, f42, f43, f44, f45, f46, f47, f48, f49, f50, f51, f52, f53, f54, f55, f56, f57, f58, f59, f60, f61, f62, f63, f64, f65, f66, f67, f68, f69, f70, f71, f72, f73, f74, f75, f76, f77, f78, f79, f80, f81, f82, f83, f84, f85, f86, f87, f88, f89, f90, f91, f92, f93, f94, f95, f96, f97, f98, f99, f100, f101, f102, f103, f104, f105, f106, f107, f108, f109, f110, f111, f112, f113, f114, f115, f116, f117, f118, f119, f120, f121, f122, f123, f124, f125, f126, f127, f128, f129, f130, f131, f132, f133, f134, f135, f136, f137, f138, f139, f140, f141, f142, f143, f144, f145, f146, f147, f148, f149, f150, f151, f152, f153, f154, f155, f156, f157, f158, f159, f160, f161, f162, f163, f164, f165, f166, f167, f168, f169, f170, f171, f172, f173, f174, f175, f176, f177, f178, f179, f180, f181, f182, f183, f184, f185, f186, f187, f188, f189, f190, f191, f192, f193, f194, f195, f196, f197, f198, f199, f200, f201, f202, f203, f204, f205, f206, f207, f208, f209, f210, f211, f212, f213, f214, f215, f216, f217, f218, f219, f220, f221, f222, f223, f224, f225, f226, f227, f228, f229, f230, f231, f232, f233, f234, f235, f236, f237, f238, f239, f240, f241, f242, f243, f244, f245, f246, f247, f248, f249, f250, f251, f252, f253, f254)
