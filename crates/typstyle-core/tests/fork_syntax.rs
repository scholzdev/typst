//! Tests for the syntax this fork adds to Typst: `match` expressions,
//! or-patterns, typed patterns, `is` type hints, the `is`, `is not`, and
//! `|` operators, revoke and unset rules, `type` and `enum` declarations,
//! constant path patterns, patterns after `is` in `if` and
//! `while` conditions, `try` expressions, the none operators `??`, `?.`, and
//! `T?`, return types, function types, constructor patterns, and
//! `private let`.

use typstyle_core::{Config, Typstyle};

/// Formats the input at the given width and checks the output and that
/// formatting it again changes nothing.
#[track_caller]
fn check(width: usize, input: &str, expected: &str) {
    let typstyle = Typstyle::new(Config::new().with_width(width));
    let output = typstyle.format_text(input).render().unwrap();
    assert_eq!(output, expected);
    assert_eq!(typstyle.format_text(&output).render().unwrap(), output);
}

#[test]
fn match_stays_flat_when_it_fits() {
    check(
        80,
        "#let f(x)=match x{0=>\"zero\",_=>\"many\"}",
        "#let f(x) = match x { 0 => \"zero\", _ => \"many\" }\n",
    );
    check(
        80,
        "#let x=match 1{_=>match 2{_=>3}}",
        "#let x = match 1 { _ => match 2 { _ => 3 } }\n",
    );
}

#[test]
fn match_breaks_into_one_arm_per_line() {
    let expected = "\
#let f(x) = match x {
  0 => \"zero\",
  1 | 2 => \"small\",
  n if n < 0 => \"negative\",
  _ => \"many\",
}
";
    check(
        30,
        "#let f(x)=match x{0=>\"zero\",1|2=>\"small\",n if n < 0=>\"negative\",_=>\"many\"}",
        expected,
    );
    // A line break after the brace keeps the arms broken, like other lists.
    check(
        80,
        "#let f(x) = match x {\n0 => \"zero\", _ => \"many\"}",
        "\
#let f(x) = match x {
  0 => \"zero\",
  _ => \"many\",
}
",
    );
}

#[test]
fn match_patterns_and_guards() {
    check(
        80,
        "#let f(x)=match x{n is int if n>0=>n,s is str=>s,(a,..rest)=>a,(x:y)=>y,_=>none}",
        "\
#let f(x) = match x {
  n is int if n > 0 => n,
  s is str => s,
  (a, ..rest) => a,
  (x: y) => y,
  _ => none,
}
",
    );
}

#[test]
fn match_path_patterns() {
    check(
        80,
        "#let f(x)=match x{art.info=>1,m.art.warnung|art.fehler=>2,_=>3}",
        "#let f(x) = match x { art.info => 1, m.art.warnung | art.fehler => 2, _ => 3 }\n",
    );
    check(80, "#if x is art.info{1}", "#if x is art.info { 1 }\n");
}

#[test]
fn match_range_patterns() {
    check(
        80,
        "#let f(x)=match x{1..=3=>1,-2..=-1|5..=6=>2,_=>3}",
        "#let f(x) = match x { 1..=3 => 1, -2..=-1 | 5..=6 => 2, _ => 3 }\n",
    );
}

#[test]
fn match_keeps_comments() {
    let input = "\
#let f(x) = match x { // first
  0 => \"a\", /* zero */
  // own line
  _ => \"b\",
}
";
    check(
        80,
        input,
        "\
#let f(x) = match x {
  // first
  0 => \"a\", /* zero */
  // own line
  _ => \"b\",
}
",
    );
}

#[test]
fn match_arm_bodies_are_not_wrapped() {
    check(
        40,
        "#let f = x => match x { 0 => \"aaaaaaaaaaaa\", _ => \"bbbbbbbbbbbbbbbb\" }",
        "\
#let f = x => match x {
  0 => \"aaaaaaaaaaaa\",
  _ => \"bbbbbbbbbbbbbbbb\",
}
",
    );
    check(
        80,
        "#{ let x = match 1 { 1 => { let a = 2; a } , _ => none } }",
        "\
#{
  let x = match 1 {
    1 => {
      let a = 2
      a
    },
    _ => none,
  }
}
",
    );
}

#[test]
fn type_hints_on_parameters() {
    check(
        80,
        "#let f(x:float=1,..args:int)=x\n#let add=(x:int,y:int)=>x+y\n#let k(x : \"left\"|\"right\")=x\n#let g(a=1,b = 2)=a",
        "\
#let f(x: float = 1, ..args: int) = x
#let add = (x: int, y: int) => x + y
#let k(x: \"left\" | \"right\") = x
#let g(a = 1, b = 2) = a
",
    );
    check(80, "#let n:int?=none", "#let n: int? = none\n");
    check(
        80,
        "// @edition typst\n#let f(x:1,y : 2)=x",
        "// @edition typst\n#let f(x: 1, y: 2) = x\n",
    );
}

#[test]
fn type_operators() {
    check(
        80,
        "#let y=x is not str and x is int|none",
        "#let y = x is not str and x is int | none\n",
    );
    check(80, "#let y = x not in (1, 2)", "#let y = x not in (1, 2)\n");
}

#[test]
fn revoke_rules() {
    check(80, "#revoke   raw", "#revoke raw\n");
    check(
        80,
        "#revoke heading.where( level:1 )  if  plain",
        "#revoke heading.where(level: 1) if plain\n",
    );
    check(
        80,
        "#show link:it=>{revoke underline;it}",
        "#show link: it => {\n  revoke underline\n  it\n}\n",
    );
    check(80, "#show link:revoke  underline", "#show link: revoke underline\n");
    check(
        80,
        "#revoke   raw  with   builtin  if  plain",
        "#revoke raw with builtin if plain\n",
    );
}

#[test]
fn unset_rules() {
    check(80, "#unset   text", "#unset text\n");
    check(80, "#unset text( fill ,size )", "#unset text(fill, size)\n");
    check(
        80,
        "#unset  math.equation(numbering)  if  plain",
        "#unset math.equation(numbering) if plain\n",
    );
    check(80, "#show heading:unset  text(fill)", "#show heading: unset text(fill)\n");
    check(80, "#{unset text;[a]}", "#{\n  unset text\n  [a]\n}\n");
    check(
        20,
        "#unset text(fill, size, weight, style)",
        "#unset text(\n  fill,\n  size,\n  weight,\n  style,\n)\n",
    );
    // `unset` is still an identifier elsewhere.
    check(80, "#let unset=1\n#unset", "#let unset = 1\n#unset\n");
    check(80, "#unset( 1 )", "#unset(1)\n");
}

#[test]
fn type_definitions() {
    check(80, "#type  point( x ,y )", "#type point(x, y)\n");
    check(80, "#private  type  point( x ){}", "#private type point(x) {}\n");
    check(80, "#record  point( x ,y ){}", "#record point(x, y) {}\n");
    check(80, "#private  record  p( x )", "#private record p(x)\n");
    // Without a name and parentheses, `record` stays an identifier.
    check(80, "#let record=1\n#record", "#let record = 1\n#record\n");
    check(
        80,
        "#{type  point(x)\nlet p=point(1)}",
        "#{\n  type point(x)\n  let p = point(1)\n}\n",
    );
    // Without a name and parentheses, `type` stays a function.
    check(80, "#type( 1 )", "#type(1)\n");
    check(
        80,
        "#type point(x:int,y:int,label=none)",
        "#type point(x: int, y: int, label = none)\n",
    );
    check(
        80,
        "#type point(x,y) {let zero=point(0,0)\nshow:it=>[(#it.x, #it.y)]}",
        "\
#type point(x, y) {
  let zero = point(0, 0)
  show: it => [(#it.x, #it.y)]
}
",
    );
    check(
        30,
        "#type callout(body, kind: \"info\" | \"warning\" = \"info\")",
        "\
#type callout(
  body,
  kind: \"info\"
    | \"warning\" = \"info\",
)
",
    );
}

#[test]
fn enum_definitions() {
    check(
        80,
        "#enum  art( info ,warnung, fehler, )",
        "#enum art(info, warnung, fehler)\n",
    );
    check(
        80,
        "#enum art(info,fehler) {let ernst(a)=a!=art.info}",
        "#enum art(info, fehler) { let ernst(a) = a != art.info }\n",
    );
    check(
        80,
        "#enum art(info,fehler) {let ernst(a)=a!=art.info\nlet standard=art.info}",
        "\
#enum art(info, fehler) {
  let ernst(a) = a != art.info
  let standard = art.info
}
",
    );
    check(
        30,
        "#enum level(lowest, low, medium, high, highest)",
        "\
#enum level(
  lowest,
  low,
  medium,
  high,
  highest,
)
",
    );
    check(
        80,
        "#enum form(circle( r : length ),dot)",
        "#enum form(circle(r: length), dot)\n",
    );
    check(80, "#let enum = 1", "#let enum = 1\n");
    check(80, "#private  enum  e(a)", "#private enum e(a)\n");
    check(80, "#enum[ A ]", "#enum[ A ]\n");
}

#[test]
fn enum_payload_variants() {
    check(
        50,
        "#enum form(kreis(r:length),rechteck(b:length,h:length=1cm),leer)",
        "\
#enum form(
  kreis(r: length),
  rechteck(b: length, h: length = 1cm),
  leer,
)
",
    );
    check(
        30,
        "#enum form(rechteck(breite: length, hoehe: length = 1cm))",
        "\
#enum form(
  rechteck(
    breite: length,
    hoehe: length = 1cm,
  ),
)
",
    );
}

#[test]
fn constructor_patterns() {
    check(
        80,
        "#let f(x)=match x{form.kreis( r )=>r,form.rechteck(b,..)=>b,m.form.rechteck(h:hh,b:_)=>hh,punkt(x,..rest)=>x}",
        "\
#let f(x) = match x {
  form.kreis(r) => r,
  form.rechteck(b, ..) => b,
  m.form.rechteck(h: hh, b: _) => hh,
  punkt(x, ..rest) => x,
}
",
    );
    check(
        80,
        "#let f(x)=match x{form.kreis(r is length)=>r,form.paar((a,b),_)=>a}",
        "#let f(x) = match x { form.kreis(r is length) => r, form.paar((a, b), _) => a }\n",
    );
    check(80, "#if x is form.kreis(r){r}", "#if x is form.kreis(r) { r }\n");
    check(
        30,
        "#if x is form.rechteck(breite, hoehe: h) { h }",
        "\
#if x is form.rechteck(
  breite,
  hoehe: h,
) { h }
",
    );
}

#[test]
fn is_patterns_in_conditions() {
    check(
        80,
        "#if pair is(a,b) [#a] else if x is(n is int,){n} else [none]",
        "#if pair is (a, b) [#a] else if x is (n is int,) { n } else [none]\n",
    );
    check(
        80,
        "#{while list is (head,..rest){list=rest;head}}",
        "#{\n  while list is (head, ..rest) {\n    list = rest\n    head\n  }\n}\n",
    );
    check(
        80,
        "#let f(x)=if x is (t is (int|none),)and t!=none{t}",
        "#let f(x) = if x is (t is (int | none),) and t != none { t }\n",
    );
    check(80, "#if x is(name:n,..)  [#n]", "#if x is (name: n, ..) [#n]\n");
    // Parentheses around the chain would hide the names from the body, so
    // only the patterns and the operands without names may break.
    check(
        20,
        "#if point is (x, y) and x > 0 and y > 0 [right]",
        "#if point is (\n  x,\n  y,\n) and x > 0 and (\n  y > 0\n) [right]\n",
    );
}

#[test]
fn try_catch() {
    check(
        80,
        "#let x=try{json(\"a.json\")}catch e{(:)}",
        "#let x = try { json(\"a.json\") } catch e { (:) }\n",
    );
    check(80, "#try [#f()]   catch    [fallback]", "#try [#f()] catch [fallback]\n");
    check(
        80,
        "#{try{let a=1;f(a)}\ncatch err{err.message}}",
        "#{\n  try {\n    let a = 1\n    f(a)\n  } catch err { err.message }\n}\n",
    );
}

#[test]
fn none_operators() {
    check(
        80,
        "#let t=config?.title??\"Untitled\"",
        "#let t = config?.title ?? \"Untitled\"\n",
    );
    check(80, "#(a??b??c)", "#(a ?? b ?? c)\n");
    check(80, "#x?.y  #x?.f(1) #x\\?.y", "#x?.y  #x?.f(1) #x\\?.y\n");
    check(80, "#{a?.b.c?.d(1,2)}", "#{ a?.b.c?.d(1, 2) }\n");
    check(
        80,
        "#let f(x:int?,y:(int|str)?=none)=x is int? or y is not str?",
        "#let f(x: int?, y: (int | str)? = none) = x is int? or y is not str?\n",
    );
    check(
        80,
        "#let f(x:array<person>,y:dictionary<str,array<int?>>)=1\n#(x is array<form.kreis>)",
        "#let f(x: array<person>, y: dictionary<str, array<int?>>) = 1\n#(x is array<form.kreis>)\n",
    );
    check(
        80,
        "#let x:color?=none\n#type box(fill:color?=none)\n#match v{n is int?=>n,_=>0}",
        "#let x: color? = none\n#type box(fill: color? = none)\n#match v { n is int? => n, _ => 0 }\n",
    );
    check(
        30,
        "#{let v=document.settings?.page?.margin?.left??default.margin}",
        "#{\n  let v = (\n    document\n      .settings\n      ?.page\n      ?.margin\n      ?.left\n      ?? default.margin\n  )\n}\n",
    );
}

#[test]
fn return_types() {
    check(
        80,
        "#let area(b:length,h:length)->length=b*h\n#let f(x)  ->  int?=x\n#let g()->\"a\"|\"b\"={\"a\"}",
        "\
#let area(b: length, h: length) -> length = b * h
#let f(x) -> int? = x
#let g() -> \"a\" | \"b\" = { \"a\" }
",
    );
    check(
        40,
        "#let rectangle-area(width: length, height: length) -> length = width * height",
        "\
#let rectangle-area(
  width: length,
  height: length,
) -> length = width * height
",
    );
    check(80, "#let f(x) -> /* type */ int = x", "#let f(x) -> /* type */ int = x\n");
}

#[test]
fn function_types() {
    check(
        80,
        "#let g:int->bool=x=>x>0\n#let f(h:(int,str)->bool,k:()->content)->int->int=x=>x\n#(f is(int->bool)|none)",
        "\
#let g: int -> bool = x => x > 0
#let f(h: (int, str) -> bool, k: () -> content) -> int -> int = x => x
#(f is (int -> bool) | none)
",
    );
}

#[test]
fn private_let() {
    check(
        80,
        "#private  let helper(x)=x*2\n#private let (a,b)=(1,2)\n#private type t(x)\n#private enum e(a,b)",
        "#private let helper(x) = x * 2\n#private let (a, b) = (1, 2)\n#private type t(x)\n#private enum e(a, b)\n",
    );
    check(80, "#private let x=1; text", "#private let x = 1; text\n");
    check(80, "#{private;let private=1}", "#{\n  private\n  let private = 1\n}\n");
}

#[test]
fn math_attachments_keep_their_grouping() {
    check(80, "$f_i(x), 1/f_a(x), f_1', f'(x)$\n", "$f_i(x), 1/f_a(x), f_1', f'(x)$\n");
}

#[test]
fn match_without_subject() {
    check(
        80,
        "#let f(n)=match{n>1=>\"big\",_=>\"small\"}",
        "#let f(n) = match { n > 1 => \"big\", _ => \"small\" }\n",
    );
}

#[test]
fn interpolated_strings_stay_verbatim() {
    check(
        80,
        "#let s=\"a \\(  n*2 ) b \\(f( \"x\\(1 )\" ))\"",
        "#let s = \"a \\(  n*2 ) b \\(f( \"x\\(1 )\" ))\"\n",
    );
}

#[test]
fn if_let_round_trips() {
    check(
        80,
        "#if   let x   =   f(1)  { x } else if let   y { y }",
        "#if let x = f(1) { x } else if let y { y }\n",
    );
}
