#import "../../../components/index.typ": docs-chapter

#show: docs-chapter.with(
  title: "Styling",
  route: "/reference/styling",
  description: "All concepts needed to style your document with Typst.",
)

Typst includes a flexible styling system that automatically applies styling of your choice to your document. With _set rules,_ you can configure basic properties of elements. This way, you create most common styles. However, there might not be a built-in property for everything you wish to do. For this reason, Typst further supports _show rules_ that can completely redefine the appearance of elements.

= Set rules <set-rules>
With set rules, you can customize the appearance of elements. They are written as a @function[function call] to an @function:element-functions[element function] preceded by the `{set}` keyword (or `[#set]` in markup). Only optional parameters of that function can be provided to the set rule. Refer to each function's documentation to see which parameters are optional. In the example below, we use two set rules to change the @text.font[font family] and @heading.numbering[heading numbering].

```example
#set heading(numbering: "I.")
#set text(
  font: "New Computer Modern"
)

= Introduction
With set rules, you can style
your document.
```

A top level set rule stays in effect until the end of the file. When nested inside of a code or content block, it is only in effect until the end of that block. With a block, you can thus restrict the effect of a rule to a particular segment of your document. Below, we use a content block to scope the list styling to one particular list.

```example
This list is affected: #[
  #set list(marker: [--])
  - Dash
]

This one is not:
- Bullet
```

Sometimes, you'll want to apply a set rule conditionally. For this, you can use a _set-if_ rule.

```example
#let task(body, critical = false) = {
  set text(red) if critical
  [- #body]
}

#task(critical: true)[Food today?]
#task(critical: false)[Work deadline]
```

= Show rules <show-rules>
With show rules, you can deeply customize the look of a type of element. The most basic form of show rule is a _show-set rule._ Such a rule is written as the `{show}` keyword followed by a @selector[selector], a colon and then a set rule. The most basic form of selector is an @function:element-functions[element function]. This lets the set rule only apply to the selected element. In the example below, headings become dark blue while all other text stays black.

```example
#show heading: set text(navy)

= This is navy-blue
But this stays black.
```

With show-set rules you can mix and match properties from different functions to achieve many different effects. But they still limit you to what is predefined in Typst. For maximum flexibility, you can instead write a _transformational_ show rule that defines how to format an element from scratch. To write such a show rule, replace the set rule after the colon with an arbitrary @function[function]. This function receives the element in question and can return arbitrary content. The function is often defined inline as `{it => ..}` using the @function:unnamed[unnamed function syntax]. The function's parameter is typically named `it` by convention.

The available @reference:scripting:fields[fields] on the element passed to the function match the parameters of the respective element function. Below, we define a show rule that formats headings for a fantasy encyclopedia.

The show rule itself adds tilde characters around the title (these must be escaped with a backslash because otherwise they would indicate a non-breaking space), emphasizes the title with italics, and then displays the heading counter after the title.

For this example, we also wanted center alignment and a different font. While we could've added these set rules into the existing show rule, we instead added them as separate show-set rules. This is good practice because now these rules can still be overridden by later show-set rules in the document, keeping styling composable. In contrast, set rules within a transformational show rule would not be overridable anymore.

```example
#set heading(numbering: "(I)")
#show heading: set align(center)
#show heading: set text(font: "Inria Serif")
#show heading: it => block[
  \~
  #emph(it.body)
  #counter(heading).display()
  \~
]

= Dragon
With a base health of 15, the dragon is the most
powerful creature.

= Manticore
While less powerful than the dragon, the manticore
gets extra style points.
```

Like set rules, show rules are in effect until the end of the current block or file.

Instead of a function, the right-hand side of a show rule can also take a literal string or content block that should be directly substituted for the element. And apart from a function, the left-hand side of a show rule can also take a number of other _selectors_ that define what to apply the transformation to:

- *Everything:* `{show: rest => ..}` \
  Transform everything after the show rule. This is useful to apply a more complex layout to your whole document without wrapping everything in a giant function call.

- *Text:* `{show "Text": ..}` \
  Style, transform or replace text.

- *Regex:* `{show regex("\w+"): ..}` \
  Select and transform text with a regular expression for even more flexibility. See the documentation of the @regex[`regex` type] for details.

- *Function with fields:* `{show heading.where(level: 1): ..}` \
  Transform only elements that have the specified fields. For example, you might want to only change the style of level-1 headings.

- *Label:* `{show <intro>: ..}` \
  Select and transform elements that have the specified label. See the documentation of the @label[`label` type] for more details.

- *Within an ancestor:* `{show raw.within(figure): ..}` \
  Transform only elements that are contained in an element matching another selector. See the documentation of @selector.within[`within`] for more details.

```example
#show "Project": smallcaps
#show "badly": "great"

We started Project in 2019
and are still working on it.
Project is progressing badly.
```

= Revoke rules <revoke-rules>
Sometimes, a rule from further up in the document is in the way. A template might underline all links, but one section needs plain links. With a _revoke rule,_ you can switch off rules for the rest of the current block or file. It consists of the `{revoke}` keyword followed by a selector. All show rules for elements matching the selector that were defined before the revoke rule are ignored, both transformational and show-set rules. Show rules defined after the revoke rule apply as usual.

```example
#show raw: set text(red)
#show raw: it => box(stroke: 0.5pt, inset: 2pt, it)

`styled`
#[
  #revoke raw
  `plain`
  #show raw: set text(blue)
  `blue`
]
`styled again`
```

The selector decides which elements the rules are revoked for, not which rules are revoked. For example, `{revoke heading.where(level: 1)}` switches off all earlier show rules for level-1 headings, including those defined with `{show heading: ..}`, while the rules keep applying to all other headings. A revoke rule also works inside of a show rule. This way, you can switch off rules for the descendants of an element:

```example
#show strong: set text(red)
#show link: revoke strong

*Red* and #link("https://typst.app")[*black*].
```

A revoke rule in a show-set rule like `{show link: revoke strong}` also switches off the earlier rules for the matched element itself. In a show rule with a function like `{show link: it => { revoke strong; it }}`, the revoke rule only affects the content the function returns: The element `it` already has the styles of earlier show-set rules applied.

Like set rules, revoke rules can be made conditional with `{if}`: `{revoke raw if plain}`. A revoke rule never switches off the built-in styling of an element by default: A heading stays bold and raw text stays monospaced after `{revoke heading}` and `{revoke raw}`. To also switch off the built-in show-set rules, like the monospaced font of raw text or the size and weight of headings, add `{with builtin}`, as in the example below. This only works with element functions, optionally with `{where}`. The built-in show rule that produces the element's output always stays, and so does the built-in styling that is part of it, like the weight of `{strong}`. To switch off set rules instead, use an @reference:styling:unset-rules[unset rule].

```example
#revoke raw with builtin
`proportional`
```

A selector switches off all matching rules. To switch off exactly one rule instead, capture it as a value by writing a set or show rule where an expression is expected, for example in a `{let}` binding. Apply the value with `{show: rule}` and switch it off again with `{revoke rule}`. Other rules for the same selector or property stay active. Revoking a rule that is not active does nothing. Show rules without a selector cannot be captured. This only works in the fork edition.

```example
#let red = show strong: set text(red)
#show strong: it => underline(it)
#show: red
*red, underlined* \
#[
  #revoke red
  *only underlined*
]
```

= Unset rules <unset-rules>
An _unset rule_ is the counterpart of a set rule: It switches off the earlier set rules for an element, so that its properties fall back to their default values for the rest of the current block or file. It consists of the `unset` keyword followed by an element function or a @reference:scripting:custom-types[custom type]. Set rules after the unset rule apply as usual.

```example
#set text(fill: blue, size: 14pt)
#set heading(numbering: "1.")
= Numbered
#[
  #unset text
  #unset heading
  = Plain
  Default text
]
```

To reset only some properties, list them in parentheses. The other properties keep the values that earlier set rules gave them:

```example
#set text(fill: blue, size: 14pt)
Blue and large

#unset text(fill)
Large

#set text(fill: red)
Red and large
```

Show-set rules that set properties of the element are switched off, too. Unset rules also work as show-set rules, for example to give headings the default text color while the rest of the document is blue: `{show heading: unset text(fill)}`. Like a revoke rule in a show-set rule, such a rule applies to the matched element itself and to its descendants, but only switches off the rules defined before it. Unset rules never switch off the built-in styling of an element: A heading stays bold after `{unset text}`. Like set rules, unset rules can be made conditional with `{if}`: `{unset text(fill) if plain}`.

Unset rules work the same way for custom types: `{unset badge}` resets all named fields of the type `badge` to their defaults and `{unset badge(fill)}` resets only its fill. Unsetting one type never affects another type or an element.

```example
#type badge(body, fill: color = aqua, inset: length = 3pt) {
  show: it => box(fill: it.fill, inset: it.inset, it.body)
}

#set badge(fill: yellow, inset: 6pt)
#badge[A]
#unset badge(fill)
#badge[B]
#unset badge
#badge[C]
```

Unlike `{set}` and `{show}`, `unset` is not a reserved keyword. It only starts an unset rule when an identifier follows it on the same line, so you can still use `unset` as the name of a variable or function.
