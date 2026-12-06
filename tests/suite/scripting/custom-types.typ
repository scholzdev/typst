// Test custom types declared with `type`.

--- custom-type-basic eval ---
#type point(_ x: int | float, _ y: int | float)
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
#type point(x, y)
#test(point(1, 2), point(1, 2))
#test(point(1, 2) == point(1, 3), false)
#test(point(1, 2) == [point(x: 1, y: 2)], false)

--- custom-type-is eval ---
#type point(x, y)
#type pair(a, b)
#test(point(1, 2) is point, true)
#test(point(1, 2) is pair, false)
#test(point(1, 2) is content, true)
#test(point(1, 2) is point | none, true)
#test(1 is point, false)
#test([a] is point, false)

--- custom-type-named-fields eval ---
#type callout(body, kind: "info" | "warning" = "info")
#let c = callout[Hi]
#test(c.body, [Hi])
#test(c.has("kind"), false)
#test(repr(c), "callout(body: [Hi])")
#test(callout(kind: "warning")[Hi].kind, "warning")

--- custom-type-unset-field eval ---
#type callout(body, kind = "info")
// Error: 14-18 field "kind" in callout is not known at this point
#callout[Hi].kind

--- custom-type-unknown-field eval ---
#type point(x, y)
// Error: 14-15 point does not have field "z"
#point(1, 2).z

--- custom-type-hint-mismatch eval ---
#type point(_ x: int, _ y: int)
// Error: 11-14 expected integer, found string
#point(1, "a")

--- custom-type-hint-convert eval ---
#type scaled(_ factor: float)
#test(scaled(2).factor, 2.0)
#test(type(scaled(2).factor), float)

--- custom-type-default-hint-mismatch eval ---
// Error: 29-30 expected length, found integer
// Hint: 29-30 a length needs a unit - did you mean 5pt?
#type spaced(size: length = 5)

--- custom-type-missing-field eval ---
#type point(x, y)
// Error: 2-10 missing argument: y
#point(1)

--- custom-type-unexpected-argument eval ---
#type point(x, y)
// Error: 14-15 unexpected argument
#point(1, 2, 3)

--- custom-type-named-not-positional eval ---
#type callout(body, kind = "info")
// Error: 15-24 unexpected argument
#callout([a], "warning")

--- custom-type-methods eval ---
#type point(x, y) {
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
#type point(x, y)
// Error: 2-17 type point has no method `add`
#point(1, 2).add(point(1, 2))

--- custom-type-scope-unknown eval ---
#type point(x, y)
// Error: 8-12 type point does not contain field `zero`
#point.zero

--- custom-type-name-not-in-scope eval ---
#type point(x, y) {
  let me = point
}
#test(point.me, point)
// Error: 8-13 type point does not contain field `point`
#point.point

--- custom-type-body-value eval ---
// Error: 21-26 the body of a type can only define bindings and a default show rule
// Hint: 21-26 this expression produces a value of type integer
#type point(x, y) { 1 + 2 }

--- custom-type-body-two-show-rules eval ---
#type point(x, y) {
  show: it => [A]
  // Error: 3-18 a type can only have one default show rule
  show: it => [B]
}

--- custom-type-body-show-not-function eval ---
// Error: 27-30 the default show rule of a type must be a function
// Hint: 27-30 try `show: it => ..`
#type point(x, y) { show: [A] }

--- custom-type-sink eval ---
// Error: 16-22 a type cannot have an argument sink
#type point(x, ..rest)

--- custom-type-destructuring eval ---
// Error: 13-19 expected a field name
#type point((a, b))

--- custom-type-identity eval ---
// Evaluating the same definition twice yields the same type.
#let make() = {
  type point(x, y)
  point
}
#test(make(), make())
#test(make()(1, 2), make()(1, 2))

--- custom-type-identity-captures eval ---
// A definition with different captured values yields different types.
#let make(default) = {
  type point(x, y = default)
  point
}
#test(make(1) == make(1), true)
#test(make(1) == make(2), false)

--- custom-type-distinct-definitions eval ---
#type a(x)
#type b(x)
#test(a == b, false)
#test(a(1) == b(1), false)

--- custom-type-in-closure eval ---
// The body of a type may capture variables of an enclosing function.
#let make(offset) = {
  type shifted(x) {
    let value(s) = s.x + offset
  }
  shifted(1).value()
}
#test(make(2), 3)

--- custom-type-recursive-field eval ---
#type point(x, y)
#type line(_ start: point, _ end: point)
#let l = line(point(0, 0), point(1, 1))
#test(l.end.x, 1)

--- custom-type-recursive-field-mismatch eval ---
#type point(x, y)
#type line(_ start: point, _ end: point)
// Error: 7-8 expected point, found integer
#line(1, point(1, 1))

--- custom-type-import eval ---
#import "modules/types.typ": point, origin
#test(origin, point(0, 0))
#test(origin is point, true)
#test(point.zero, origin)

--- custom-type-call-not-declaration eval ---
// `type` only declares a type when a name and parentheses follow.
#test(type(1), int)
#test(type("a"), str)
#let f = type
#test(f(1.0), float)

--- custom-type-markup-not-declaration paged ---
#type to get the type: #type(1)

--- custom-type-legacy-let eval ---
// Error: 2-5 `let` cannot declare a type
// Hint: 2-5 try removing `let` and the `=` before the body
// Hint: 2-5 `typst migrate` does this for whole files
// Error: 20-21 the body of a type or enum follows without `=`
#let type point(x) = {}

--- custom-type-self-reference eval ---
#type chain(value, next: chain? = none) {
  // Error: 24-28 field "next" in chain is not known at this point
  let length(c) = if c.next == none { 1 } else { 1 + c.next.length() }
}
#let c = chain(1, next: chain(2, next: chain(3)))
#test(c.length(), 3)

--- custom-type-hoisted-mutual eval ---
// Declarations in one block can refer to each other in any order.
#type tree(label, children: array = ()) {
  let leaves(t) = t.children.map(c => if c is leaf { 1 } else { c.leaves() }).sum(default: 0)
}
#type leaf(label, parent: tree? = none)
#let t = tree("root", children: (leaf("a"), tree("b", children: (leaf("c"), leaf("d")))))
#test(t.leaves(), 3)

--- custom-type-hoisted-in-function eval ---
// A function declared before a type can use it once it is called.
#let make() = point(1, 2)
#type point(x, y)
#test(make().x, 1)

--- custom-type-hoisted-in-block eval ---
#let f() = {
  let make() = pair(1, 2)
  type pair(a, b)
  make().b
}
#test(f(), 2)

--- custom-type-hoisted-after-its-definitions eval ---
// A type that uses a definition exists only below it, so that a change to the
// definition is a change to the type.
// Error: 15-20 unknown variable `point`
// Hint: 15-20 `point` is only declared later, on line 5
// Hint: 15-20 code above a type's declaration can refer to it only below the definitions and imports that the type uses
#let make() = point(1)
#let origin = 0
#type point(x, y: int = origin)
#make()

--- custom-type-before-declaration eval ---
// Error: 2-13 point is used before its declaration
// Hint: 2-13 before its declaration, a type can only be referred to, as in a type hint or a function that runs later
#point(1, 2)
#type point(x, y)

--- custom-type-set-before-declaration eval ---
// Error: 2-17 point is used before its declaration
// Hint: 2-17 before its declaration, a type can only be referred to, as in a type hint or a function that runs later
#set point(x: 1)
#type point(x = 0)

--- custom-type-shadow-name eval ---
// `type` is not a keyword: these still mean what they meant before.
#let type = 1
#test(type, 1)

--- custom-type-closure-named-type eval ---
#let type(x) = x + 1
#test(type(1), 2)

--- custom-type-default-repr paged ---
#type point(x, y)
#point(1, 2)

--- custom-type-default-show paged ---
#type badge(body, fill = aqua) {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}
#badge[A] #badge(fill: yellow)[B]

--- custom-type-show-context paged ---
// The default show rule runs with context.
#type here-marker(name) {
  show: it => [#it.name on page #here().page()]
}
#here-marker("A")

--- custom-type-body-field-name eval ---
#type point(x, y) {
  // Error: 7-8 a binding in the body of a type cannot have the name of a field
  // Hint: 7-8 x is a field of point
  let x = 1
}

--- custom-type-too-many-fields eval ---
// Error: 1426-1430 a type can have at most 254 fields
#type wide(f0, f1, f2, f3, f4, f5, f6, f7, f8, f9, f10, f11, f12, f13, f14, f15, f16, f17, f18, f19, f20, f21, f22, f23, f24, f25, f26, f27, f28, f29, f30, f31, f32, f33, f34, f35, f36, f37, f38, f39, f40, f41, f42, f43, f44, f45, f46, f47, f48, f49, f50, f51, f52, f53, f54, f55, f56, f57, f58, f59, f60, f61, f62, f63, f64, f65, f66, f67, f68, f69, f70, f71, f72, f73, f74, f75, f76, f77, f78, f79, f80, f81, f82, f83, f84, f85, f86, f87, f88, f89, f90, f91, f92, f93, f94, f95, f96, f97, f98, f99, f100, f101, f102, f103, f104, f105, f106, f107, f108, f109, f110, f111, f112, f113, f114, f115, f116, f117, f118, f119, f120, f121, f122, f123, f124, f125, f126, f127, f128, f129, f130, f131, f132, f133, f134, f135, f136, f137, f138, f139, f140, f141, f142, f143, f144, f145, f146, f147, f148, f149, f150, f151, f152, f153, f154, f155, f156, f157, f158, f159, f160, f161, f162, f163, f164, f165, f166, f167, f168, f169, f170, f171, f172, f173, f174, f175, f176, f177, f178, f179, f180, f181, f182, f183, f184, f185, f186, f187, f188, f189, f190, f191, f192, f193, f194, f195, f196, f197, f198, f199, f200, f201, f202, f203, f204, f205, f206, f207, f208, f209, f210, f211, f212, f213, f214, f215, f216, f217, f218, f219, f220, f221, f222, f223, f224, f225, f226, f227, f228, f229, f230, f231, f232, f233, f234, f235, f236, f237, f238, f239, f240, f241, f242, f243, f244, f245, f246, f247, f248, f249, f250, f251, f252, f253, f254)

--- custom-type-eval-several eval ---
// Evaluated code has no distinct spans, yet each declaration gets its type.
#let (punkt, art, name) = eval(
  "type punkt(_ x: int)\nenum art(a, b)\ntype name(_ s: str)\n(punkt, art, name)",
)
#test(punkt(1).x, 1)
#test(art.b == art.a, false)
#test(name("x").s, "x")
#test(punkt == name, false)

--- custom-type-eval-markup eval ---
#eval(
  "#type punkt(_ x: int)\n#enum art(a, b)\n#test(punkt(1).x, 1) #test(repr(art.b), \"art.b\")",
  mode: "markup",
)

--- custom-type-eval-mutual eval ---
#let size = eval(
  ```
  type tree(children: array = ()) {
    let size(t) = t.children.map(c => if c is leaf { c.weight } else { c.size() }).sum(default: 0)
  }
  type leaf(_ weight: int, parent: tree? = none)
  tree(children: (leaf(1), tree(children: (leaf(2), leaf(3))))).size()
  ```.text,
)
#test(size, 6)

--- custom-type-eval-nested eval ---
#let (outer, inner) = eval(
  ```
  type a(_ x: int)
  let inner = {
    type b(_ s: str)
    enum c(p, q)
    (b("x").s, c.q)
  }
  type d(_ y: float)
  ((a(1).x, d(1.5).y), inner)
  ```.text,
)
#test(outer, (1, 1.5))
#test(inner.at(0), "x")
#test(repr(inner.at(1)), "c.q")

--- custom-type-fields-by-name eval ---
#type person(_ name: str, _ age: int?, title: str = "")
#test(person("Ada").age, none)
#test(person("Ada", 3).age, 3)
#test(person(age: 4, name: "Bob").name, "Bob")
#enum shape(circle(_ r: length), empty)
#test(shape.circle(r: 2pt).r, 2pt)

--- custom-type-optional-field-before-required eval ---
// Error: 20-28 a required parameter cannot follow an optional one
// Hint: 20-28 put the optional parameters last, as in `(_ name: str, _ age: int?)`
#type t(_ a: int?, _ b: int)

--- custom-type-fields-by-name-missing eval ---
#type person(_ name: str, _ age: int?)
// Error: 2-10 missing argument: name
#person()

--- custom-type-keyword-fields paged empty ---
#type person(_ name: str, age: int, title: str?)
#let p = person("Ada", age: 36)
#test((p.name, p.age, p.has("title")), ("Ada", 36, false))
#test(person("Ada", age: 36, title: "Dr.").title, "Dr.")
#show person: it => test(it.title, "Prof.")
#set person(title: "Prof.")
#person("Ada", age: 36)

--- custom-type-keyword-field-missing eval ---
#type person(_ name: str, age: int)
// Error: 2-15 missing argument: age
// Hint: 2-15 pass it by name, as in `age: ..`
#person("Ada")

--- custom-type-body-bare-field eval ---
// Error: 37-41 unknown variable `size`
// Hint: 37-41 `size` is a field of `note`, not a variable
// Hint: 37-41 read it from the instance, as in `it.size`
#type note(size: length?) { let s = size }

--- record-body-bare-field eval ---
// Error: 54-58 unknown variable `name`
// Hint: 54-58 `name` is a field of `person`, not a variable
// Hint: 54-58 read it from the record a method takes, as in `p.name`
#record person(name: str) { let label(_ p: person) = name }
#person(name: "A").label()
