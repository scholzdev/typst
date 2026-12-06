#import "../../../components/index.typ": docs-chapter, docs-table, short-or-long

#show: docs-chapter.with(
  title: "Scripting",
  route: "/reference/scripting",
  description: "Automate your document with Typst's scripting capabilities.",
)

Typst embeds a powerful scripting language. You can automate your documents and create more sophisticated styles with code. Below is an overview over the scripting concepts.

= Expressions <expressions>
In Typst, markup and code are fused into one. All but the most common elements are created with _functions._ To make this as convenient as possible, Typst provides compact syntax to embed a code expression into markup: An expression is introduced with a hash (`#`) and normal markup parsing resumes after the expression is finished. If a character would continue the expression but should be interpreted as text, the expression can forcibly be ended with a semicolon (`;`). You can @reference:syntax:escapes[escape a literal `#` or `;` with a backslash].

```example
#emph[Hello] \
#emoji.face \
#"hello".len()
```

The example above shows a few of the available expressions, including @function[function calls], @reference:scripting:fields[field accesses], and @reference:scripting:methods[method calls]. More kinds of expressions are discussed in the remainder of this chapter. A few kinds of expressions are not compatible with the hash syntax (e.g. binary operator expressions). To embed these into markup, you can use parentheses, as in `[#(1 + 2)]`.

= Blocks <blocks>
To structure your code and embed markup into it, Typst provides two kinds of _blocks:_

- *Code block:* `{{ let x = 1; x + 2 }}` \
  When writing code, you'll probably want to split up your computation into multiple statements, create some intermediate variables and so on. Code blocks let you write multiple expressions where one is expected. The individual expressions in a code block should be separated by line breaks or semicolons. The output values of the individual expressions in a code block are joined to determine the block's value. Expressions without useful output, like `{let}` bindings yield `{none}`, which can be joined with any value without effect.

- *Content block:* `{[*Hey* there!]}` \
  With content blocks, you can handle markup/content as a programmatic value, store it in variables and pass it to @function[functions]. Content blocks are delimited by square brackets and can contain arbitrary markup. A content block results in a value of type @content[content]. An arbitrary number of content blocks can be passed as trailing arguments to functions. That is, `{list([A], [B])}` is equivalent to `{list[A][B]}`.

Content and code blocks can be nested arbitrarily. In the example below, `{[hello ]}` is joined with the output of  `{a + [ the ] + b}` yielding `{[hello from the *world*]}`.

```example
#{
  let a = [from]
  let b = [*world*]
  [hello ]
  a + [ the ] + b
}
```

= #short-or-long[Bindings][Bindings and Destructuring] <bindings>
As already demonstrated above, variables can be defined with `{let}` bindings. The variable is assigned the value of the expression that follows the `=` sign. A @reference:syntax:identifiers[valid variable name] may contain `-`, but cannot start with `-`. The assignment of a value is optional, if no value is assigned, the variable will be initialized as `{none}`. The `{let}` keyword can also be used to create a @function:defining-functions[custom named function]. Variables can be accessed for the rest of the containing block (or the rest of the file if there is no containing block).

```example
#let name = "Typst"
This is #name's documentation.
It explains #name.

#let my-add(x, y) = x + y
Sum is #my-add(2, 3).
```

Let bindings can also be used to destructure @array[arrays] and @dictionary[dictionaries]. In this case, the structure of the left-hand side of the assignment should mirror the array or dictionary: With bindings corresponding by position for arrays and by key name for dictionaries. The `..` operator can be used once in the pattern to collect the remainder of the array's or the dictionary's items.

```example
#let (x, y) = (1, 2)
The coordinates are #x, #y.

#let (a, .., b) = (1, 2, 3, 4)
The first element is #a.
The last element is #b.

#let books = (
  Shakespeare: "Hamlet",
  Homer: "The Odyssey",
  Austen: "Persuasion",
)

#let (Austen,) = books
Austen wrote #Austen.

#let (Homer: h) = books
Homer wrote #h.

#let (Homer, ..other) = books
#for (author, title) in other [
  #author wrote #title.
]
```

You can use the underscore to discard elements in a destructuring pattern:

```example
#let (_, y, _) = (1, 2, 3)
The y coordinate is #y.
```

Destructuring also works in argument lists of functions ...

```example
#let left = (2, 4, 5)
#let right = (3, 2, 6)
#left.zip(right).map(
  ((a,b)) => a + b
)
```

... and on the left-hand side of normal assignments. This can be useful to swap variables among other things.

```example
#{
  let a = 1
  let b = 2
  (a, b) = (b, a)
  [a = #a, b = #b]
}
```

= Conditionals <conditionals>
With a conditional, you can display or compute different things depending on whether some condition is fulfilled. Typst supports `{if}`, `{else if}` and `{else}` expressions. When the condition evaluates to `{true}`, the conditional yields the value resulting from the if's body. Otherwise, it yields the value resulting from the else's body.

```example
#if 1 < 2 [
  This is shown
] else [
  This is not.
]
```

Each branch can have a code or content block as its body.

- `{if condition {..}}`
- `{if condition [..]}`
- `{if condition [..] else {..}}`
- `{if condition [..] else if condition {..} else [..]}`

The condition can also test whether a value fits a pattern and bind its parts for the body, as in `{if pair is (a, b) {..}}`. See @reference:scripting:is-patterns[testing patterns].

A condition of the form `{let name = value}` unwraps an optional value. If the value is `{none}`, the `{else}` branch runs. Otherwise, `{name}` is bound to the value in the `{if}` branch only. Writing `{if let name {..}}` is short for `{if let name = name {..}}`: it shadows the outer `{name}` in the body with its unwrapped value.

```example
#let advisor = none
#if let a = advisor [
  Advised by #a.
] else [
  No advisor.
]
```

= Matching <matching>
A `{match}` expression compares a value against a list of patterns and yields the body of the first arm whose pattern fits. If no arm fits, it yields `{none}`.

```example
#let describe(x) = match x {
  0 => [zero],
  1 | 2 | 3 => [small],
  (a, b) => [a pair of #a and #b],
  n if n < 0 => [negative],
  _ => [large],
}

#describe(2) \
#describe((1, 2)) \
#describe(-4) \
#describe(100)
```

Each arm has the form `{pattern => body}`, and arms are separated by commas. A pattern can be

- a literal such as `{1}`, `{-2.5}`, `{"text"}`, `{1em}`, `{true}`, `{none}`, or `{auto}`, which fits a value equal to it under `{==}`,
- a path of field accesses such as `{limits.low}` or `{art.info}`, which is evaluated and fits a value equal to it under `{==}`,
- an inclusive range of two such literals or paths, such as `{1..=3}` or `{"a"..="f"}`, which fits a value that lies between them under `{<=}`, including both ends. A value that cannot be compared with the bounds, like a string for numeric bounds, doesn't fit. The bounds must be literals or paths, not names or other expressions.
- an identifier, which fits any value and binds it to that name,
- the placeholder `{_}`, which fits any value without binding it,
- an array or dictionary pattern with the same syntax as in @reference:scripting:bindings[destructuring], whose parts are again patterns,
- a path followed by parenthesized patterns, such as `{shape.circle(r)}` or `{point(x, y)}`, which fits an instance of that @reference:scripting:enums[variant] or @reference:scripting:custom-types[custom type] and destructures its fields,
- the name of a native element function followed by named patterns for its fields, such as `{heading(level: 1, body: b)}` or `{list.item(body: b)}`, which fits content of that element and matches the given fields. Fields without a pattern are ignored, and `{..}` is allowed but not `{..rest}`. A field that the content doesn't have doesn't fit, which includes fields you can set but haven't, outside of @reference:context[context]. Naming a field the element doesn't have is an error.
- an identifier or `{_}` followed by `{is}` and a @reference:scripting:type-hints[type pattern], such as `{n is int}`, which fits if the value matches the type pattern,
- several patterns joined with `|`, which fits if any of them fits. All alternatives must bind the same names.

```example
#let grade(n) = match n {
  90..=100 => [A],
  80..=89 => [B],
  _ => [C or below],
}
#grade(85), #grade(100), #grade(12)

#show heading: it => match it {
  heading(level: 1, body: b) => smallcaps(b),
  _ => it,
}
= Title
== Subtitle
```

An identifier in a pattern always introduces a new binding, even if a variable of that name already exists. To compare against a variable, write a path to it, such as `{config.mode}`, or use a guard: an arm can have an `{if}` condition after its pattern, which must also hold for the arm to be chosen. The guard can use the bindings of its pattern.

Bindings from an arm are only visible in that arm's guard and body.

When the value is a variant of an @reference:scripting:enums[enum], a match must handle it: if no arm fits, the match fails with an error that lists the variants without an arm, instead of yielding `{none}`. With `typst check --lint`, the `non-exhaustive-match` rule finds such a match before that variant arrives, as described for @reference:scripting:enums[enums].

Without a value, `{match}` tries conditions: each arm's head is a boolean expression, the first one that holds wins, and `{_}` always applies. If no arm applies, the result is `{none}`. Arms of such a `{match}` cannot have guards, combine conditions with `{and}` instead.

```example
#let size(n) = match {
  n > 100 => [large],
  n > 10 => [medium],
  _ => [small],
}
#size(500), #size(50), #size(1)
```

= Testing patterns <is-patterns>
After `{is}`, you can also write a pattern in parentheses, as in `{pair is (a, b)}`. The test checks whether the value fits the pattern, exactly like a @reference:scripting:matching[match arm], and yields a boolean. When the test is the condition of an `{if}` or a `{while}`, the names in the pattern are bound in the body that runs when the value fits.

```example
#let pair = (1, 2)
#if pair is (a, b) [
  A pair of #a and #b.
] else [
  Not a pair.
]

#let describe(x) = if x is int [
  an integer #x
] else if x is (first, ..) [
  an array starting with #first
] else if x == none [
  nothing
] else [
  something else
]

#describe(3) \
#describe((4, 5, 6)) \
#describe(none) \
#describe("text")
```

What follows `{is}` decides what is tested:

- Parentheses hold an array or dictionary pattern with the same parts as a match arm's pattern: identifiers, which bind, `{_}`, literals and paths, which are compared under `{==}`, `{..rest}`, typed patterns such as `{n is int}`, nested patterns, and alternatives joined with `|`. As in a match arm, `|` separates alternatives, so a typed union needs parentheses: `{x is (t is (int | float),)}`.
- A path followed by parentheses, such as `{shape.circle(r)}` or `{selector(heading)}`, is decided when the test runs. If the path is an @reference:scripting:enums[enum variant] with fields or a @reference:scripting:custom-types[custom type], the parentheses hold patterns that destructure the fields of an instance, as in a match arm. Otherwise, the path is called with the expressions in the parentheses, and the value is tested against the result, so `{h is heading.where(level: 1)}` checks a heading's level.
- Anything else is a value to test against, as with a @reference:scripting:type-hints[type pattern]: a type, a union such as `{"a" | "b"}`, an optional type such as `{int?}`, or a constant such as `{art.info}`. A bare name is never a new binding here, so `{x is n}` tests `x` against the variable `n`. New names are bound only inside parentheses.

The names are only bound when the test is the condition of an `{if}` or `{while}`, or an operand of `{and}` in that condition. They flow from left to right: in `{if p is (x, y) and x > 0}`, the operand after `{and}` can use `x`, and it only runs if the pattern fits. The names are visible in the body that runs when the whole condition holds. They are neither visible in the `{else}` branch nor after the conditional, and they shadow variables of the same name only inside the body. A pattern that binds names anywhere else is an error, including after `{or}`, under `{not}`, inside parentheses, after `{is not}`, and outside a condition. To test only the shape of a value there, use `{_}` instead of names, as in `{p is (_, _)}`.

A pattern in parentheses never fits `{none}`. A typed pattern fits `{none}` only if its type accepts it, so `{(none,) is (t is int,)}` is `{false}`, while `{(none,) is (t is int?,)}` is `{true}`. This makes pattern tests a natural way to handle values that may be missing:

```example
#let config = (title: "Report", author: none)
#if config is (title: t, ..) [*#t*] \
#if config is (author: name is str, ..) [by #name] else [anonymous]
```

A `{while}` loop with a pattern tests it again before each iteration and stops as soon as the value no longer fits. Each iteration gets fresh bindings, so closures created in the body keep the values of their own iteration. Like any loop, it supports `{break}` and `{continue}`.

```example
#let queue = ("one", "two", "three")
#while queue is (head, ..rest) {
  queue = rest
  [#head ]
}
```

= Type hints <type-hints>
A parameter or `{let}` binding can say which values it accepts by following its name with a colon and a type pattern. A `{let}` binding can declare a type only for a plain name or `{_}`, not when it destructures.

A parameter with a type is named, so a call passes it with its name, as in `{scale(by: 3pt)}`. It is required, unless its type is optional, like `{note: str?}`, which makes `{none}` its default, or it has a default after the type, as in `{by: length = 1pt}`. A `_` before the name makes a typed parameter positional, as in `{_ x: float}`. A call can still pass a positional parameter by name, as in `{scale(x: 1.5)}`. A positional parameter with an optional type, like `{_ note: str?}`, can be left out and is `{none}` then. It must come after the required positional parameters. A parameter without a type, like `{x}`, is positional as well.

```example
#let scale(_ x: float, by: length = 1pt) = x * by
#let size: length = scale(2)

#scale(1, by: 3pt) \
#scale(x: 1.5) \
#size
```

A type pattern can be

- a type such as `{int}` or `{content}`, which matches values of that type,
- an element function such as `{heading}`, a selector such as `{heading.where(level: 1)}`, or a label, which matches content that the selector would match,
- any other value, such as `{"left"}`, which matches values equal to it,
- several type patterns joined with `|`, such as `{int | none}`, which matches a value if any of them does,
- an optional type such as `{int?}`, which is short for `{int | none}`,
- a function type such as `{int -> bool}`, which matches functions that fit it.

A function type lists the types of the positional parameters in parentheses before an arrow and the type of the result after it: `{(int, str) -> bool}` takes two arguments and `{() -> content}` takes none. A single parameter type needs no parentheses, as in `{int -> bool}`. The arrow binds more loosely than `|` and groups to the right, so `{int | str -> bool}` takes a union and `{int -> int -> int}` returns another function. To make a function type optional, wrap it in parentheses: `{(int -> bool)?}`.

A function fits a function type if

- it can be called with as many positional arguments as the type has parameters, where an argument sink takes any number and arguments applied with `{with}` no longer count,
- it has no required named parameter, like `{size: length}`, unless `{with}` applied it,
- each parameter with a type hint accepts the values of the corresponding parameter type, possibly after converting them like an argument,
- its declared return type, if it has one, allows only values of the result type. For a built-in function, this is the type it documents.

Parameters and results without a type fit anything, and so do the parameters of built-in functions.

```example
#let apply(_ f: int -> int, _ x: int) -> int = f(x)
#let positive: int -> bool = x => x > 0

#apply(x => x * 2, 3) #positive(-1) #(calc.abs is int -> int) #(((x, y) => x) is int -> int)
```

Function types are only written where a type is expected: after the colon of a type hint, after `{is}`, and after the `->` of a return type.

A function defined with `{let}` can also declare the type of its result after `->`, as in `{let area(_ w: length, _ h: float) -> length = w * h}`. The result is checked whenever the function returns. See @function:return-types[return types].

Type hints are evaluated once, when the function is defined. A default value must already match. When the function is called, each argument is converted the way a built-in function's argument of the same type would be. For example, an integer is accepted for a `{float}` and a string for `{content}`. An argument that doesn't match is an error at that argument. For an argument sink such as `{..nums: int}`, the hint applies to each collected argument.

The `{is}` operator tests whether a value matches a type pattern exactly, without converting it. `{is not}` negates the test.

```example
#(5 is int) \
#(5 is float) \
#("a" is not int | none) \
#(heading[A] is heading)
```

In a `{match}` arm, `{n is int}` fits only values that match exactly. Because `|` separates the arm's alternatives, a union in a match arm needs parentheses: `{n is (int | float)}`. An optional type does not: `{n is int? => ..}`. A function type does, because the arm's `=>` follows it: `{f is (int -> bool) => ..}`.

== Editions <editions>
The colon has a different meaning in upstream Typst, where the parameter `{x: 1}` is named and has the default `{1}`. To keep such files working, each file is written in an _edition:_

- In the `typst` edition, a parameter `x: d` is named and has the default `d`. Parameters cannot declare types and `{let}` bindings cannot either. A positional parameter of a function only takes positional arguments.
- In the `fork` edition, a parameter `x: T` declares the type `T` and is named, `_ x: T` is positional, and `x = d` gives the default `d`, as described above. A call can pass a positional parameter by name, as in `{f(x: 1)}`.
- The words `{match}`, `{revoke}` and `{is}` are keywords only in the `fork` edition. In the `typst` edition they are ordinary identifiers, so `{let match = 1}` works, and `{match x { .. }}`, `{revoke sel}` and `{x is T}` are not available.
- In the `fork` edition, attachments in math bind tighter to a following call or prime: `{$f_i(x)$}` reads as `{$f_(i(x))$}` there, and `{$f_1'$}` and `{$f'(x)$}` group differently as well.
- In the `fork` edition, `\(` in a string starts an interpolation, as in `{"\(n)rd"}`. In the `typst` edition, `\(` in a string stays a backslash followed by a parenthesis. `typst migrate` writes `\\(` for it.
- In the `fork` edition, every single letter in math is wrapped in `{math.var}`. It renders the same, but code that inspects math content, like `.func()`, `.fields()` or `repr`, or a show rule on math, sees a `var` element.

Files in @reference:scripting:packages[packages] use the `typst` edition, so that published packages keep working. All other files use the `fork` edition. A comment in the first line of a file overrides this: `// @edition typst` or `// @edition fork`. Everything else means the same in both editions.

The command `typst migrate` rewrites files from the `typst` edition to the `fork` edition: every named parameter `x: d` becomes `x = d`, and `\(` in a string becomes `\\(`. In every file, it also rewrites the old declarations `let type p(..) = { .. }` and `let enum e(..) = { .. }` to the current forms without `let` and `=`, and the old lint comments `// lint-allow: <rules>` to `// @allow <rules>`. It reads a file without an annotation in the `typst` edition, unless the file is already written for the `fork` edition: it only parses in the `fork` edition, or it declares a parameter with a type and a default, like `x: int = 1`. So running the command again changes nothing. A parameter whose default is a type stays a typed parameter, so a file whose only parameters with a colon are typed, like `x: int`, is left alone as well. A default counts as a type if it is the name of a built-in type or of a `{type}` or `{enum}` in the same file, or a union with `|` of names and literals that is not made of unknown names alone, like `{int | none}`, `{"a" | "b"}`, or `{lib.point | none}`. Such a union is a pattern, never a plain value; a union of unknown names alone may be a selector like `{heading | figure}`. A single literal, `{none}`, or any other name is a default. For each typed parameter it keeps, the command prints a note, in case the type was meant as a default; then write `x = int`. Annotate a file with `// @edition fork` to have the command skip its parameters entirely. The command also prints a warning, with a hint, for each equation whose attachments bind differently in the `fork` edition, since it cannot rewrite those. For a file with equations that also inspects content, it prints a note about `{math.var}`. A file that uses `{match}`, `{revoke}` or `{is}` as an identifier is not migrated; the error suggests a new name.

= Custom types <custom-types>
With a `{type}` declaration, you can define your own type. It consists of the `{type}` keyword, the type's name, and a parameter list that declares the type's _fields._ Calling the type creates an _instance_ of it, which is content and can be placed in the document like any other element.

```example
#type point(_ x: int | float, _ y: int | float)

#let p = point(1, 2)
#p.x, #p.y \
#type(p) \
#(p is point)
```

The fields follow the rules for @reference:scripting:type-hints[parameters]. A positional parameter, like `{_ x: int}` or `{x}`, is a positional field. A call can also pass it by name, as in `{point(y: 2, x: 1)}`. It is required, unless its type is optional, like `{_ note: str?}`; then it can be left out and is `{none}`. Optional positional fields come after the required ones. A named parameter is a named field. A typed one without a default, like `{size: length}`, is required. Any other, like `{note: str?}` or `{fill: color = aqua}`, is optional, and its value is its default, `{none}` for an optional type, if a call doesn't set it. Fields can have @reference:scripting:type-hints[type hints], which are checked and applied when an instance is created. A type cannot have an argument sink or destructure its parameters. As with other content, `{p.fields()}` returns the fields that were set and `{p.has("x")}` checks for one.

The optional body of a type, written as a code block after the fields, defines its scope. Every binding in it can be accessed on the type, and every function in it can be called as a method on an instance, which is then passed as the first argument. Within the body, the type is available under its name.

```example
#type point(x, y) {
  let zero = point(0, 0)
  let add(a, b) = point(a.x + b.x, a.y + b.y)
}

#let p = point(1, 2).add(point(3, 4))
#p.x, #p.y \
#(point.zero == point(0, 0))
```

A `{show}` rule without a selector in the body is the type's _default show rule._ It is a function that receives the instance and returns what it looks like in the document. It runs with @reference:context[context]. Without a default show rule, an instance shows its representation.

```example
#type badge(body, fill = aqua) {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}

#badge[New] #badge(fill: yellow)[Beta]
```

Like the parameters of an element function, the optional named fields of a type can be configured with a @reference:styling:set-rules[set rule]. The value of a set rule is checked against the field's type hint. An instance that doesn't set a field takes the value of the innermost set rule or the field's default. Within @reference:context:style-context[context], `{badge.fill}` returns that value. An @reference:styling:unset-rules[unset rule] like `{unset badge(fill)}` switches the set rules for a field off again.

```example
#type badge(body, fill: color = aqua) {
  show: it => box(fill: it.fill, inset: 3pt, it.body)
}

#set badge(fill: yellow)
#badge[A] #badge(fill: red)[B] \
#context badge.fill
```

A type can also be used in @reference:styling:show-rules[show rules] and as a selector, like an element function. A show rule on a type replaces its default show rule, and `{callout.where(kind: "warning")}` selects the instances whose fields have the given values, including fields that were set with a set rule. Instances can be labelled, queried, and counted.

```example
#type callout(
  body,
  kind: "info" | "warning" = "info",
) {
  show: it => block(stroke: 0.5pt, inset: 4pt, it.body)
}

#show callout.where(kind: "warning"): set text(red)

#callout[Check the units.]
#callout(kind: "warning")[Don't divide by zero.]
#context [#query(callout).len() callouts]
```

A binding in the body of a type cannot have the name of a field, so that `{badge.fill}` always means the same thing.

Two types are equal if they come from the same declaration with the same captured values. Evaluating a declaration again, for example in a function that is called twice, yields the same type. Besides bindings and the default show rule, the body cannot produce a value.

The word `type` only starts a declaration when a name and an opening parenthesis follow it on the same line. Otherwise, it keeps its meaning: `{type(x)}` is the @type[type function], and `type` can be the name of a variable or appear in markup text.

Types and enums are _hoisted_: they are available in the whole block or file that declares them, also before the declaration. This lets declarations refer to each other in any order, for example in the type hints of their fields, and lets a function that is defined earlier use a type once it is called. Creating an instance or writing a set rule for a type before its declaration has run is an error, since its fields are not known yet.

```example
#type person(name, pet: animal? = none)
#type animal(name, owner: person? = none)

#let ada = person("Ada", pet: animal("Rex"))
#ada.pet.name
```

= Records <records>
A record is a @reference:scripting:custom-types[custom type] whose instances are plain, immutable values instead of content. Declare one with `{record}` instead of `{type}`. Its fields are readable directly, without `{context}`, since no set rule can change them. Fields with a default value are plain defaults, and a field typed as `{T?}` is `{none}` if left out. A record has no settable fields, so a set rule on it is an error, and so is assigning to one of its fields: create a new record instead.

Bindings in the body are methods, as for enums. Records are equal if they have the same type and equal fields, work with `{is}` and constructor patterns like other custom types, and are shown as their representation, like a dictionary.

```example
#record person(name: str, id: str, advisor: str?, city: str = "Bremen") {
  let label(_ p: person) -> str = p.name + " (" + p.id + ")"
}
#let p = person(name: "A", id: "1")
#p.label() \
#p.advisor \
#(p == person(name: "A", id: "1")) \
#match p { person(name: n, ..) => n }
```

= Enums <enums>
With an `{enum}` declaration, you can define a type with a fixed set of values, its _variants._ It consists of the `{enum}` keyword, the enum's name, and its variants in parentheses. Each variant is written as a path through the enum, like `{art.info}`. A variant without fields is a plain value, not content: in markup, it shows its representation. Its `name` field holds the variant's name as a string.

```example
#enum art(info, warning, error)

#art.info #art.error.name #type(art.info) #art.variants()
```

A variant is only equal to itself: variants of two different enums are never equal, even if they have the same names. Enums can be used in @reference:scripting:type-hints[type hints] like any other type, for example as `{art}`, `{art?}`, or `{art | str}`, and `{x is art}` checks whether a value is one of the enum's variants. The enum itself has no constructor, and accessing a variant it does not have is an error.

Like a @reference:scripting:custom-types[custom type], an enum can have a body after its variants that defines its scope. Every function in it can be called as a method on a variant, which is then passed as the first argument. Within the body, the enum and its variants are already available.

```example
#enum art(info, warning, error) {
  let serious(a) = a != art.info
  let label(a) = match a {
    art.info => [Note],
    art.warning => [Warning],
    art.error => [Error],
  }
}

#art.warning.label() #art.info.serious()
```

Enums work well with @reference:scripting:matching[`{match}`]: a path like `{art.info}` is a pattern that fits that variant. If no arm fits a variant, the match fails and names the variants without an arm. This makes it easy to update all matches when you add a variant. An arm with `{_}` or a type pattern like `{a is art}` handles all variants.

Enums can type the fields of a @reference:scripting:custom-types[custom type], so that set rules, unset rules, and selectors like `{callout.where(kind: kind.warning)}` accept only its variants.

```example
#enum kind(info, warning)
#type callout(body, kind: kind = kind.info) {
  show: it => block(stroke: 0.5pt, inset: 4pt)[*#it.kind.name:* #it.body]
}

#show callout.where(kind: kind.warning): set text(red)
#callout[Check the units.]
#set callout(kind: kind.warning)
#callout[Don't divide by zero.]
```

A variant can have fields, written as a parameter list after its name like the fields of a @reference:scripting:custom-types[custom type]. Calling such a variant creates an instance of it, which works like an instance of a custom type: it is content, has fields, and can be configured with set rules and styled with show rules. The type of an instance is the enum, so `{s is shape}` holds for every variant, while `{s is shape.circle}` checks for one. Variants with and without fields can be mixed.

```example
#enum shape(
  circle(_ radius: length),
  square(_ side: length, fill: color = aqua),
  dot,
) {
  let width(s) = match s {
    shape.circle(r) => 2 * r,
    shape.square(side, ..) => side,
    shape.dot => 0pt,
  }
  show: it => match it {
    shape.circle(r) => box(circle(radius: r)),
    shape.square(side, fill) => box(square(size: side, fill: fill)),
  }
}

#shape.circle(4pt) #shape.square(8pt) \
#shape.square(8pt).width() \
#(shape.circle(4pt) is shape.circle)
```

A path followed by parenthesized patterns, like `{shape.square(side, fill: f)}`, fits an instance of that variant and destructures its fields. Positional patterns take the fields in definition order, named ones like `{fill: f}` take a field by name, `{..}` ignores the remaining fields, and `{..rest}` binds them as a dictionary. Without `{..}`, the pattern must cover every field, so that adding a field to a variant points you to the patterns to update. A value that is not an instance of the variant doesn't fit, but a pattern whose shape doesn't match the variant, for example with too many fields, is an error. These patterns work in `{match}` and after `{is}`, and also for instances of custom types, like `{point(x, y)}`. A field that wasn't set when the instance was created gets its value from set rules, so destructuring it requires @reference:context[context]. A `{_}` doesn't read its field. For the check that a match handles all variants, a variant counts as handled by a pattern like `{shape.circle(r)}` whose parts fit any value, or by a type pattern like `{s is shape.circle}`.

The error only occurs once a variant without an arm reaches the match. With `typst check --lint`, the `non-exhaustive-match` rule reports such a match before that and names the missing variants. It checks a match whose arms refer to exactly one enum declared in the same file, also one declared further down or one in whose body the match is. Arms count as for the error: only unguarded arms, a unit variant with its path like `{art.info}`, a variant with fields with a pattern like `{shape.circle(r)}` or `{shape.circle(..)}`, and a type pattern like `{s is shape.circle}`. An arm with literal fields, like `{shape.circle(1pt)}`, handles nothing, and an arm with `{_}`, a name, or `{a is shape}` handles all variants. In the enum's default show rule, and in a show rule on the enum like `{show shape: it => match it {..}}`, only variants with fields need an arm, since only their instances arrive there. The rule skips a match whose arms refer to an enum from another file, to more than one enum, or to a value that could hold a variant, like a field of a dictionary. A match it reports gets no `missing-default-arm` warning, since adding a `{_}` arm fixes both. A `// @allow non-exhaustive-match` comment silences the rule on the next line.

Each variant with fields can be used in set, unset, and show rules, like `{set shape.square(fill: red)}`, `{unset shape.square}`, `{show shape.circle: ..}`, or `{show shape.square.where(fill: red): ..}`. As with custom types, only fields with a default can be set. A show rule on the enum itself, like `{show shape: ..}`, applies to the instances of all its variants, and the enum can also be revoked and queried. Set and unset rules on the whole enum and `{shape.where(..)}` are errors, because its variants don't share fields. A `{show}` rule without a selector in the body of an enum is the default show rule of all its variants with fields. An enum without such variants cannot have one.

The word `enum` only starts a declaration when a name and an opening parenthesis follow it on the same line, so the @enum[enum element], as in `{enum[A][B]}` or `{enum.item}`, and bindings named `enum` keep working. Like types, enums are hoisted. Two enums are equal if they come from the same declaration with the same captured values. A binding in the body cannot have the name of a variant or of a variant's field, and besides bindings and the default show rule, the body cannot produce a value.

= Loops <loops>
With loops, you can repeat content or compute something iteratively. Typst supports two types of loops: `{for}` and `{while}` loops. The former iterate over a specified collection whereas the latter iterate as long as a condition stays fulfilled. Just like blocks, loops _join_ the results from each iteration into one value.

In the example below, the three sentences created by the for loop join together into a single content value and the length-1 arrays in the while loop join together into one larger array.

```example
#for c in "ABC" [
  #c is a letter.
]

#let n = 2
#while n < 10 {
  n = (n * 2) - 1
  (n,)
}
```

For loops can iterate over a variety of collections:

- `{for value in array {..}}` \
  Iterates over the items in the @array[array]. The destructuring syntax described in @reference:scripting:bindings[Let binding] can also be used here.

- `{for pair in dict {..}}` \
  Iterates over the key-value pairs of the @dictionary[dictionary]. The pairs can also be destructured by using `{for (key, value) in dict {..}}`. It is more efficient than `{for pair in dict.pairs() {..}}` because it doesn't create a temporary array of all key-value pairs.

- `{for letter in "abc" {..}}` \
  Iterates over the characters of the @str[string]. Technically, it iterates over the grapheme clusters of the string. Most of the time, a grapheme cluster is just a single codepoint. However, a grapheme cluster could contain multiple codepoints, like a flag emoji.

- `{for byte in bytes("😀") {..}}` \
  Iterates over the @bytes[bytes], which can be converted from a @str[string] or @read[read] from a file without encoding. Each byte value is an @int[integer] between `{0}` and `{255}`.

To control the execution of the loop, Typst provides the `{break}` and `{continue}` statements. The former performs an early exit from the loop while the latter skips ahead to the next iteration of the loop.

```example
#for letter in "abc nope" {
  if letter == " " {
    break
  }

  letter
}
```

The body of a loop can be a code or content block:

- `{for .. in collection {..}}`
- `{for .. in collection [..]}`
- `{while condition {..}}`
- `{while condition [..]}`
- `{while value is pattern {..}}`, see @reference:scripting:is-patterns[testing patterns]

= Error handling <try-catch>
A `{try}` expression evaluates a block and, if that fails with an error, evaluates a fallback block instead. The value of the whole expression is the value of whichever block ran last. After `{catch}`, you can name the error to use it in the fallback.

```example
#let parse(text) = try { int(text) } catch { 0 }
#parse("12") \
#parse("twelve")

#try {
  assert(1 > 2, message: "math broke")
} catch err [
  Failed: #err.message
]
```

The error is a dictionary with three keys:

- `message`: The message of the error, as a @str[string].
- `hints`: An @array[array] of the hints that accompany the error, as strings.
- `errors`: An array of all errors that occurred, each a dictionary with its own `message` and `hints`. Most failures produce a single error, but some, like a call to @eval with several syntax errors, produce more. The `message` and `hints` keys of the outer dictionary repeat those of the first error.

Both blocks can be code or content blocks, independently of each other, and the expression works anywhere an expression does: `{let x = try {..} catch err {..}}` or `[#try [..] catch [..]]` in markup. The name after `{catch}` is optional and only visible in the fallback block. To pass an error on after inspecting it, raise a new one with @panic, for example `{panic(err.message)}`.

```example
#let read-config(text) = try {
  eval(text)
} catch err {
  (error: err.message, count: err.errors.len())
}

#read-config("(size: 12pt)") \
#read-config("(size: )")
```

User-level errors are caught: failed function calls, type errors, failed @assert[assertions], calls to @panic, and files that are missing or can't be parsed. Errors that mean Typst stopped evaluating to protect itself are not caught and always end compilation: exceeding the maximum function call depth, a loop that seems to be infinite, a cyclic import or include, and exceeding the maximum show rule, layout, or grouping depth. Syntax errors in the file that contains the `{try}` are reported before anything is evaluated, so they can't be caught either.

Keep the following in mind when using `{try}`:

- *Nothing is rolled back.* Changes to variables from outside the `{try}` block that happen before the error stay in effect, and so do warnings emitted before the error. Variables defined inside the failed block are gone, as with any block.
- *Only errors during construction are caught.* A content block is evaluated into content right away, but some of its parts run only later, during layout: the bodies of `{context}` expressions, show rules, and other functions that Typst calls while laying out the document. An error in those parts happens after the `{try}` is done and is not caught. So `{try}` around content only catches errors that happen while the content is constructed.
- *Control flow passes through.* A `{break}`, `{continue}`, or `{return}` in the `{try}` block takes effect normally if the block reaches it without an error.

Like `{unset}`, `{try}` and `{catch}` are only keywords where they start a `try` expression, so you can still use them as names elsewhere. `{try}` starts an expression if a block follows it on the same line. In code, `{catch}` may start the line after the `{try}` block, like `{else}`. Write a space between `{try}` and a content block, as `{try[..]}` calls a function named `try`.

= Fields <fields>
You can use _dot notation_ to access fields on a value. For values of type @content, you can also use the @content.fields[`fields`] function to list the fields.

The value in question can be either:
- a @dictionary[dictionary] that has the specified key,
- a @symbol[symbol] that has the specified modifier,
- a @module[module] containing the specified definition,
- @content[content] consisting of an element that has the specified field. The available fields match the arguments of the @function:element-functions[element function] that were given when the element was constructed.

```example
#let it = [= Heading]
#it.body \
#it.depth \
#it.fields()

#let dict = (greet: "Hello")
#dict.greet \
#emoji.face

```

== Field accessors <field-accessors>
A dot followed by a field name, without a value in front, is a _field accessor_: a function that reads that field from its argument. `{.name}` is short for `{it => it.name}`. This is handy with functions that take a function, like @array.map or the `key` of @array.sorted. Accessors can chain fields and use `?.`, which yields `{none}` when a value in the chain is `{none}` or a dictionary lacks the key.

```example
#let people = (
  (name: "Ada", born: 1815),
  (name: "Alan", born: 1912),
)
#people.sorted(key: .born).map(.name) \
#((a: (b: 1)), (a: none)).map(.a?.b)
```

An accessor can also call methods on any value in the chain, like `{.name.trim().len()}` or `{.split(sep)}`. The arguments are evaluated on each call and can use the variables in scope. Naming a method without calling it, as in `{.len}`, is an error.

= Methods <methods>
A _method call_ is a convenient way to call a function that is scoped to a value's @type[type]. For example, we can call the @str.len function in the following two equivalent ways:

```example
#str.len("abc") is the same as
#"abc".len()
```

The structure of a method call is `{value.method(..args)}` and its equivalent full function call is `{type(value).method(value, ..args)}`. The documentation of each type lists its scoped functions. You cannot currently define your own methods.

```example
#let values = (1, 2, 3, 4)
#values.pop() \
#values.len() \

#("a, b, c"
    .split(", ")
    .join[ --- ])

#"abc".len() is the same as
#str.len("abc")
```

There are a few special functions that modify the value they are called on (e.g. @array.push). These functions _must_ be called in method form. In some cases, when the method is only called for its side effect, its return value should be ignored (and not participate in joining). The canonical way to discard a value is with a let binding: `{let _ = array.remove(1)}`.

= Handling none <none-handling>
Many values can be missing: an optional parameter defaults to `{none}`, a dictionary may lack a key, and some fields are `{none}` when they are not set. Three operators make such values short to handle.

The _none-coalescing_ operator `{a ?? b}` yields `b` if `a` is `{none}` and `a` otherwise. Only `{none}` counts as missing, so `{0 ?? 1}` and `{false ?? true}` keep the left side. The right side is only evaluated when it is needed, and a chain such as `{a ?? b ?? c}` takes the first value that is not `{none}`. It binds more loosely than `{or}` and more tightly than assignments, so `{let x = a or b ?? c}` means `{let x = (a or b) ?? c}`.

An _optional field access_ `{a?.b}` and an _optional method call_ `{a?.f(x)}` yield `{none}` if `a` is `{none}`. Then the rest of the field and method chain is skipped as well, including the arguments of later calls: `{a?.b.c}` and `{a?.f(x).g()}` are `{none}` without evaluating `x`. On a dictionary, `{d?.key}` also yields `{none}` and skips the rest if the dictionary has no such key. For other values, a missing field stays an error, and a plain `.` later in the chain still fails on `{none}` unless the chain was skipped before it. Parentheses end the chain: `{(a?.b).c}` fails if `a` is `{none}`.

```example
#let config = (title: "Report", page: (margin: 2cm))

#(config?.title ?? "Untitled") \
#(config?.page?.margin ?? 1cm) \
#(config?.author?.name ?? "anonymous") \
#(config?.author?.name.len() ?? 0)
```

A method that modifies its value, such as `{arr?.push(x)}`, does nothing and does not evaluate its arguments if the chain is skipped. You can't assign through an optional access, as in `{a?.b = 1}`, because a skipped chain has no place to assign to.

In type hints and after `{is}`, a type followed directly by `?` is _optional:_ `{int?}` is short for `{int | none}`. This works in the type hints of parameters, `{let}` bindings, and fields of custom types, and in typed patterns of match arms and of patterns after `{is}`, where it needs no parentheses. A named parameter with an optional type defaults to `{none}`. Elsewhere, `?` is not an operator.

```example
#let greet(name: str?) = [Hello, #(name ?? "world")!]
#greet() \
#greet(name: "Anna") \
#(none is int?) \
#match 5 {
  n is int? => [an integer or nothing],
  _ => [something else],
}
```

Type hints can also describe what a collection holds. `{array<T>}` accepts arrays whose elements all match `{T}`, and `{dictionary<V>}` or `{dictionary<str, V>}` accepts dictionaries whose values all match `{V}`. The type of dictionary keys is always `{str}`, so it is optional. The arguments are full type hints, so `{array<int | str>}`, `{array<str?>}`, and `{array<array<int>>}` work. The `<` must directly follow the type, and these forms only exist in type hints and after `{is}`. A mismatch names the element, as in `{expected array<str>, found array containing integer at index 1}`.

```example
#let total(xs: array<int>) = xs.sum(default: 0)
#total(xs: (1, 2, 3)) \
#((a: 1, b: 2) is dictionary<int>) \
#((1, "a") is array<int>)
```

Pattern tests combine well with these operators. `{if config?.author is (name: n, ..) [..]}` runs only if every step of the chain is present and the author has a name.

With `typst check --lint`, the `maybe-none` rule warns about a field access, method call, arithmetic operation, or comparison on a value that may be `{none}`: a parameter or variable with an optional type, or the result of an optional access. A use is fine after a check such as `{if x != none}` or `{if x is str}`, inside `{x != none and ..}`, after an early `{return}` for `{none}`, and with `?.` or `??`. A `// @allow maybe-none` comment silences the rule on the next line.

In markup, `?.` continues an embedded expression like `.` does, so `#x?.y` is the optional field `y` of `x`. To write a question mark and a dot after an embedded expression, escape the question mark: `#x\?.y`. A `?` that is not followed by a field name, such as in `#x?`, is text as before.

= Modules <modules>
You can split up your Typst projects into multiple files called _modules._ A module can refer to the content and definitions of another module in multiple ways:

- *Including:* `{include "bar.typ"}` \
  Evaluates the file at the @path[path] `bar.typ` and returns the resulting @content[content].

- *Import:* `{import "bar.typ"}` \
  Evaluates the file at the @path[path] `bar.typ` and inserts the resulting @module[module] into the current scope as `bar` (filename without extension). You can use the `as` keyword to rename the imported module: `{import "bar.typ" as baz}`. You can import nested items using dot notation: `{import "bar.typ": baz.a}`.

- *Import items:* `{import "bar.typ": a, b}` \
  Evaluates the file at the @path[path] `bar.typ`, extracts the values of the variables `a` and `b` (that need to be defined in `bar.typ`, e.g. through `{let}` bindings) and defines them in the current file. Replacing `a, b` with `*` loads all variables defined in a module. You can use the `as` keyword to rename the individual items: `{import "bar.typ": a as one, b as two}`

Instead of a string or @path[path], you can also use a @module[module value], as shown in the following example:

```example
#import emoji: face
#face.grin
```

== Private bindings <private>
Every top-level binding of a file is part of its module, so other files can import it. Writing `{private}` directly before `{let}`, `{type}`, or `{enum}` keeps a binding out of the module: the file that defines it can use it as usual, but a wildcard import skips it, and importing it by name or accessing it as a field of the module is an error. This works for all kinds of `{let}` bindings, including functions and destructuring, and for custom types and enums. Bindings stay public unless they are marked.

```typ
// In utils.typ
#private let scale = 1.5
#let enlarge(size) = size * scale
```

```typ
// In main.typ
#import "utils.typ": *
#enlarge(10pt) // Works.
#scale // Error: unknown variable `scale`.
```

Only top-level bindings can be private, since bindings in blocks and functions are never visible to other files. `{private}` is a keyword only before `{let}`, `{type}`, or `{enum}`, so it remains usable as a variable name. The documentation that `typst doc` generates for a module leaves private bindings out, and the linter reports private bindings that their file does not use.

= Packages <packages>
To reuse building blocks across projects, you can also create and import Typst _packages._ A package import is specified as a triple of a namespace, a name, and a version.

```example
>>> #let add(x, y) = x + y
<<< #import "@preview/example:0.1.0": add
#add(2, 7)
```

The `preview` namespace contains packages shared by the community. You can find all available community packages on #link("https://typst.app/universe")[Typst Universe].

If you are using Typst locally, you can also create your own system-local packages. For more details on this, see the #link("https://github.com/typst/packages")[package repository].

= Operators <operators>
The following table lists all available unary and binary operators with effect, arity (unary, binary) and precedence level (higher binds stronger). Some operations, such as @calc.rem-euclid[modulus], do not have a special syntax and can be achieved using functions from the @calc module.

#docs-table(
  table.header[Operator][Effect][Arity][Precedence],

  [`{-}`],
  [Negation],
  [Unary],
  [8],

  [`{+}`],
  [No effect (exists for symmetry)],
  [Unary],
  [8],

  [`{*}`],
  [Multiplication],
  [Binary],
  [7],

  [`{/}`],
  [Division],
  [Binary],
  [7],

  [`{+}`],
  [Addition],
  [Binary],
  [6],

  [`{-}`],
  [Subtraction],
  [Binary],
  [6],

  [`{|}`],
  [Union of type patterns or selectors],
  [Binary],
  [6],

  [`{==}`],
  [Check equality],
  [Binary],
  [5],

  [`{!=}`],
  [Check inequality],
  [Binary],
  [5],

  [`{<}`],
  [Check less-than],
  [Binary],
  [5],

  [`{<=}`],
  [Check less-than or equal],
  [Binary],
  [5],

  [`{>}`],
  [Check greater-than],
  [Binary],
  [5],

  [`{>=}`],
  [Check greater-than or equal],
  [Binary],
  [5],

  [`{in}`],
  [Check if in collection],
  [Binary],
  [5],

  [`{not in}`],
  [Check if not in collection],
  [Binary],
  [5],

  [`{is}`],
  [Check if a value matches a type pattern or a pattern],
  [Binary],
  [5],

  [`{is not}`],
  [Check if a value does not match a type pattern],
  [Binary],
  [5],

  [`{not}`],
  [Logical "not"],
  [Unary],
  [5],

  [`{and}`],
  [Short-circuiting logical "and"],
  [Binary],
  [4],

  [`{or}`],
  [Short-circuiting logical "or"],
  [Binary],
  [3],

  [`{??}`],
  [Short-circuiting none-coalescing],
  [Binary],
  [2],

  [`{=}`],
  [Assignment],
  [Binary],
  [1],

  [`{+=}`],
  [Add-Assignment],
  [Binary],
  [1],

  [`{-=}`],
  [Subtraction-Assignment],
  [Binary],
  [1],

  [`{*=}`],
  [Multiplication-Assignment],
  [Binary],
  [1],

  [`{/=}`],
  [Division-Assignment],
  [Binary],
  [1],
)
