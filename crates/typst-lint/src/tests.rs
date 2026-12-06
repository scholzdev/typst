use typst::Features;
use typst::foundations::{SilentBindingGuard, Value};
use typst::{Library, LibraryExt};
use typst_library::diag::{Severity, SourceDiagnostic};
use typst_syntax::{
    DiagSpanKind, FileId, RootedPath, Source, Span, VirtualPath, VirtualRoot,
};

use crate::rules::LATEX_COMMANDS;
use crate::{Config, Level, Lint, lint_file, lint_project};

/// A lint as `(rule id, linted text)`.
type Found = (&'static str, String);

fn source(path: &str, text: &str) -> Source {
    let path = RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap());
    Source::new(FileId::new(path), text)
}

fn found(lints: &[Lint], sources: &[Source]) -> Vec<Found> {
    lints
        .iter()
        .map(|lint| {
            let DiagSpanKind::Number { id, num, sub_range } = lint.diagnostic.span.get()
            else {
                return (lint.rule.id, String::new());
            };
            let source = sources.iter().find(|s| s.id() == id).unwrap();
            let range = source.range(num, sub_range).unwrap();
            (lint.rule.id, source.text()[range].into())
        })
        .collect()
}

/// Lints a file that is the project's entry point.
fn lint(text: &str) -> Vec<Found> {
    lint_with(text, &Config::default())
}

fn lint_with(text: &str, config: &Config) -> Vec<Found> {
    let main = source("main.typ", text);
    found(&lint_file(&main, true, config), &[main])
}

fn hints(text: &str) -> Vec<String> {
    let main = source("main.typ", text);
    lint_file(&main, true, &Config::default())
        .into_iter()
        .flat_map(|lint| lint.diagnostic.hints.into_iter().map(|hint| hint.v.into()))
        .collect()
}

fn lint_found(id: &'static str, text: &str) -> Found {
    (id, text.into())
}

#[test]
fn test_if_set() {
    assert_eq!(
        lint("#if draft { set text(red) }"),
        [lint_found("if-set", "set text(red)")]
    );
    assert_eq!(hints("#if draft { set text(red) }"), ["use `set text(red) if draft`"]);
    // An `if let` can't become a `set .. if`, as its condition is not a boolean.
    assert!(hints("#if let c = color { set text(c) }").iter().all(|h| !h.contains(" if ")));
    assert_eq!(
        lint("#if a [#show: emph] else { set text(red); show: strong }"),
        [
            lint_found("if-set", "show: emph"),
            lint_found("if-set", "set text(red)"),
            lint_found("if-set", "show: strong"),
        ]
    );
    assert_eq!(
        hints("#if a {} else { set text(red) }"),
        ["set and show rules only apply to the rest of the block they are in"]
    );
}

#[test]
fn test_if_is_set() {
    assert_eq!(
        lint("#if y is (x,) { set text(x) }"),
        [lint_found("if-set", "set text(x)")]
    );
    assert_eq!(
        hints("#if y is (x,) { set text(x) }"),
        ["set and show rules only apply to the rest of the block they are in"]
    );
    assert_eq!(hints("#if y is int { set text(y) }"), ["use `set text(y) if y is int`"]);
}

#[test]
fn test_if_revoke() {
    assert_eq!(lint("#if draft { revoke raw }"), [lint_found("if-set", "revoke raw")]);
    assert_eq!(hints("#if draft { revoke raw }"), ["use `revoke raw if draft`"]);
    assert_eq!(lint("#if draft { revoke raw; [Draft] }"), []);
}

#[test]
fn test_if_unset() {
    assert_eq!(lint("#if draft { unset text }"), [lint_found("if-set", "unset text")]);
    assert_eq!(
        hints("#if draft { unset text(fill) }"),
        ["use `unset text(fill) if draft`"]
    );
    assert_eq!(lint("#if draft { unset text; [Draft] }"), []);
    assert_eq!(lint("#unset text(fill) if draft"), []);
    assert_eq!(
        lint(
            "#let unset = 1
#if draft { unset }"
        ),
        []
    );
}

#[test]
fn test_if_set_with_content_after() {
    assert_eq!(lint("#if draft { set text(red); [Draft] }"), []);
    assert_eq!(lint("#if draft [#set text(red)\n Draft]"), []);
    assert_eq!(lint("#if draft { set text(red); let x = 1; x }"), []);
    assert_eq!(lint("#set text(red) if draft"), []);
}

#[test]
fn test_show_set() {
    assert_eq!(
        lint("#show heading: it => { set text(red); it }"),
        [lint_found("show-set", "it => { set text(red); it }")]
    );
    assert_eq!(
        hints("#show heading: it => [#set text(red)\n#it]"),
        ["use `show heading: set text(red)`"]
    );
    assert_eq!(
        hints("#show: body => { set text(red); set par(justify: true); body }"),
        ["use one show-set rule per set rule: `set text(red)`, `set par(justify: true)`"]
    );
    assert_eq!(lint("#show heading: it => { set text(red); emph(it) }"), []);
    assert_eq!(lint("#show heading: it => { set text(red); [#it] }"), []);
    assert_eq!(lint("#show heading: it => it"), []);
    assert_eq!(lint("#show heading: set text(red)"), []);
}

#[test]
fn test_if_let_bindings() {
    assert_eq!(lint("#let opt = none\n#if let opt { opt }"), []);
    assert_eq!(lint("#let a = none\n#if let x = a { x }"), []);
}

#[test]
fn test_unused_binding() {
    assert_eq!(lint("#{ let x = 1 }"), [lint_found("unused-binding", "x")]);
    assert_eq!(
        lint("#let size = 1pt\n#text(size: 2pt)[A]"),
        [lint_found("unused-binding", "size")]
    );
    assert_eq!(lint("#let (a, b) = (1, 2)\n#a"), [lint_found("unused-binding", "b")]);
    assert_eq!(
        lint("#let e = 1\n#try { 2 } catch e [#e]"),
        [lint_found("unused-binding", "e")]
    );
    assert_eq!(
        lint("#try { let x = 1; panic() } catch { 0 }"),
        [lint_found("unused-binding", "x")]
    );
    assert_eq!(
        lint("#let a = 1\n#if (2,) is (a,) [#a]"),
        [lint_found("unused-binding", "a")]
    );
    assert_eq!(
        lint("#let f(n) = if n > 0 { f(n - 1) }"),
        [lint_found("unused-binding", "f")]
    );
    assert_eq!(
        hints("#{ let x = 1 }"),
        ["if this is intentional, prefix it with an underscore: `_x`"]
    );
}

#[test]
fn test_used_binding() {
    assert_eq!(lint("#{ let x = 1; x }"), []);
    assert_eq!(lint("#let x = 1\n#try { x } catch e [#e]"), []);
    assert_eq!(lint("#let y = 1\n#try { panic() } catch { y }"), []);
    assert_eq!(lint("#{ let x = 1; let x = x + 1; x }"), []);
    assert_eq!(lint("#let alpha2 = 1\n$alpha2$"), []);
    assert_eq!(lint("#let point = (x: 1)\n$point.x$"), []);
    assert_eq!(lint("#let f(n) = n\n#f(1)"), []);
    assert_eq!(lint("#let x = 1\n#let g(y = x) = y\n#g()"), []);
    assert_eq!(lint("#let x = 1\n#for i in range(x) [#i]"), []);
    assert_eq!(lint("#let k = 1\n#match 2 { n if n > k => n, _ => none }"), []);
    assert_eq!(lint("#let t = int\n#match 2 { n is t => n, _ => none }"), []);
    assert_eq!(lint("#let c = (a: 1)\n#match 2 { c.a => 1, _ => none }"), []);
    assert_eq!(lint("#let p = (1, 2)\n#if p is (a, b) [#a #b]"), []);
    assert_eq!(lint("#let p = (1, 2)\n#if p is (a, b) and a > 0 [#b]"), []);
    assert_eq!(lint("#let t = int\n#if (2,) is (n is t,) [#n]"), []);
    assert_eq!(lint("#let t = int\n#if 2 is t [two]"), []);
    assert_eq!(lint("#let c = (a: 1)\n#if (1,) is (c.a,) [one]"), []);
    assert_eq!(lint("#let l = (1,)\n#while l is (h, ..t) { l = t; h }"), []);
    assert_eq!(lint("#{ let _x = 1 }"), []);
    assert_eq!(lint("#{ let x = (a: 1); x.a = 2 }"), []);
    assert_eq!(lint("#let n = 1\n#type p(x: int = n)\n#p()"), []);
    assert_eq!(lint("#let t = int\n#let f(x) -> t = x\n#f(1)"), []);
    assert_eq!(lint("#type p(x) {}\n#let f(x) -> p? = none\n#f(1)"), []);
    assert_eq!(lint("#type p(x) { let zero = p(0) }\n#p.zero"), []);
    assert_eq!(lint("#type p(x) { let helper = 1 }\n#p(1)"), []);
    assert_eq!(lint("#enum e(a) { let f(x) = x == e.a }\n#e.a"), []);
    // Types are visible before their declaration.
    assert_eq!(lint("#let f() = p(1)\n#type p(x)\n#f()"), []);
    assert_eq!(lint("#{ let f(x: p) = x; f; type p(x) }"), []);
    assert_eq!(lint("#type a(b: b?)\n#type b(a: a?)\n#a(none)"), []);
    // After `is`, the names in a call are arguments.
    assert_eq!(lint("#let l = 1\n#if 2 is heading.where(level: l) [no]"), []);
    assert_eq!(lint("#type m(x)\n#if m(1) is m(y) [#y]"), []);
}

#[test]
fn test_unused_type() {
    assert_eq!(
        lint("#type p(x) { let zero = p(0) }"),
        [lint_found("unused-binding", "p")]
    );
    assert_eq!(
        lint("#enum e(a) { let first = e.a }"),
        [lint_found("unused-binding", "e")]
    );
}

#[test]
fn test_function_group() {
    let parity = "#let is-even(n) = if n == 0 { true } else { is-odd(n - 1) }\n\
                  #let is-odd(n) = if n == 0 { false } else { is-even(n - 1) }\n";
    assert_eq!(lint(&format!("{parity}#is-even(2)")), []);
    assert_eq!(lint("#{ let f() = g(); let g() = 1; f() }"), []);
    assert_eq!(
        lint("#{ let f() = g(); let x = 1; let g() = x; f() }"),
        [lint_found("unused-binding", "g")]
    );
    assert_eq!(
        lint("#let f() = { let a() = b(); let b() = g(); a() }\n#let g() = 1\n#f()"),
        []
    );
}

#[test]
fn test_top_level_binding_outside_main() {
    let library = source("lib.typ", "#let helper = 1\n#{ let local = 2 }");
    assert_eq!(
        found(&lint_file(&library, false, &Config::default()), &[library]),
        [lint_found("unused-binding", "local")]
    );
}

#[test]
fn test_private_binding_outside_main() {
    let library = source(
        "lib.typ",
        "#private let helper = 1\n#private let used = 2\n#let public = used\n\
         #private let (a, _b) = (3, 4)\n#private type token(x)\n\
         #private let f() = g()\n#private let g() = f()",
    );
    assert_eq!(
        found(&lint_file(&library, false, &Config::default()), &[library]),
        [
            lint_found("unused-binding", "helper"),
            lint_found("unused-binding", "a"),
            lint_found("unused-binding", "token"),
        ]
    );
}

#[test]
fn test_unused_import() {
    // Names in the type arguments of a hint are used.
    assert_eq!(lint("#import \"a.typ\": person\n#let f(x: array<person>) = x\n#f"), []);
    assert_eq!(
        lint(
            "#import \"a.typ\": person\n#let f(x: dictionary<str, array<person>>) = x\n#f"
        ),
        []
    );
    assert_eq!(lint("#import \"a.typ\": b, c\n#c"), [lint_found("unused-import", "b")]);
    assert_eq!(lint("#import \"a.typ\": b as d\n#b"), [lint_found("unused-import", "d")]);
    assert_eq!(lint("#import \"a.typ\""), [lint_found("unused-import", "\"a.typ\"")]);
    assert_eq!(lint("#import \"a.typ\" as m"), [lint_found("unused-import", "m")]);
    assert_eq!(lint("#import \"a.typ\"\n#a.b"), []);
    assert_eq!(lint("#import \"a.typ\": *"), []);
    assert_eq!(lint("#import \"a.typ\" as m: b\n#m\n#b"), []);
}

#[test]
fn test_latex_command() {
    assert_eq!(lint("$a cdot b$"), [lint_found("latex-command", "cdot")]);
    assert_eq!(hints("$a cdot b$"), ["use `dot.op` instead"]);
    assert_eq!(lint("#let cdot = sym.dot\n$a cdot b$"), []);
    assert_eq!(lint("$a dot b$"), []);
    assert_eq!(lint("#cdot"), []);
}

#[test]
fn test_latex_commands_match_the_library() {
    let library = Library::new([]);
    let math = library.math.scope();
    let guard = SilentBindingGuard::new(Features::default());
    for &(latex, typst) in LATEX_COMMANDS {
        assert!(math.get(latex).is_none(), "`{latex}` is defined in math");
        let mut parts = typst.split('.');
        let base = parts.next().unwrap();
        let value = math
            .get(base)
            .unwrap_or_else(|| panic!("`{base}` is not defined in math"))
            .read(&guard)
            .unwrap()
            .clone();
        match value {
            Value::Symbol(mut symbol) => {
                for modifier in parts {
                    symbol = symbol
                        .modified((), modifier)
                        .unwrap_or_else(|_| panic!("`{typst}` is no symbol"));
                }
            }
            _ => assert_eq!(parts.next(), None, "`{base}` has no modifiers"),
        }
    }
}

#[test]
fn test_missing_default_arm() {
    assert_eq!(
        lint("#match 1 { 1 => \"one\", 2 => \"two\" }"),
        [lint_found("missing-default-arm", "match")]
    );
    assert_eq!(
        lint("#match 1 { n if n > 0 => n }"),
        [lint_found("missing-default-arm", "match")]
    );
    assert_eq!(lint("#match 1 { 1 => \"one\", _ => \"many\" }"), []);
    assert_eq!(lint("#match 1 { 1 => \"one\", n => n }"), []);
    assert_eq!(lint("#match 1 { 1 => \"one\", (_) => none }"), []);
    assert_eq!(lint("#match 1 { 1 | _ => none }"), []);
    assert_eq!(lint("#match true { true => 1, false => 0 }"), []);
    assert_eq!(lint("#enum e(a, b)\n#match e.a { e.a => 1, e.b | (e.a) => 2 }"), []);
    assert_eq!(
        lint("#enum e(a, b)\n#match e.a { e.a => 1, 2 => 2 }"),
        [lint_found("non-exhaustive-match", "match")]
    );
    assert_eq!(
        lint("#enum e(a, b)\n#match e.a { e.a | e.b => 1, 2 => 2 }"),
        [lint_found("missing-default-arm", "match")]
    );
    assert_eq!(lint("#enum e(a(x: int), b)\n#match e.b { e.a(x) => x, e.b => 0 }"), []);
    assert_eq!(
        lint("#enum e(a, b)\n#match e.a { e.a => 1 }\n#match 1 { 1 => 2 }"),
        [
            lint_found("non-exhaustive-match", "match"),
            lint_found("missing-default-arm", "match"),
        ]
    );
    assert_eq!(
        lint("#type p(x)\n#match 1 { p(y) => y }"),
        [lint_found("missing-default-arm", "match")]
    );
}

#[test]
fn test_allow_comments() {
    assert_eq!(lint("// @allow if-set\n#if a { set text(red) }"), []);
    assert_eq!(lint("#if a { set text(red) } // @allow if-set"), []);
    assert_eq!(lint("//@allow if-set\n#if a { set text(red) }"), []);
    assert_eq!(lint("// @allow unused-binding, if-set\n#if a { set text(red) }"), []);
    assert_eq!(
        lint("// @allow show-set\n#if a { set text(red) }"),
        [lint_found("if-set", "set text(red)")]
    );
    assert_eq!(
        lint("// @allow if-set\n\n#if a { set text(red) }"),
        [lint_found("if-set", "set text(red)")]
    );
    assert_eq!(
        lint("// @allowed if-set\n#if a { set text(red) }"),
        [lint_found("if-set", "set text(red)")]
    );
    // The old marker no longer silences anything; `typst migrate` rewrites it.
    assert_eq!(
        lint("// lint-allow: if-set\n#if a { set text(red) }"),
        [lint_found("if-set", "set text(red)")]
    );
}

#[test]
fn test_config() {
    let config = Config::from_manifest(
        "[package]\nname = \"x\"\n\n[tool.lint]\nif-set = \"allow\"\nunused-binding = \"error\"\n",
    )
    .unwrap();
    let main = source("main.typ", "#if a { set text(red) }\n#{ let x = 1 }");
    let lints = lint_file(&main, true, &config);
    assert_eq!(found(&lints, &[main]), [lint_found("unused-binding", "x")]);
    assert_eq!(lints[0].diagnostic.severity, Severity::Error);
    assert_eq!(config.level(crate::rule("show-set").unwrap()), Level::Warn);
}

#[test]
fn test_config_errors() {
    assert_eq!(
        Config::from_manifest("[tool.lint]\nif-sett = \"allow\"").unwrap_err(),
        "unknown lint rule `if-sett`"
    );
    assert_eq!(
        Config::from_manifest("[tool.lint]\nif-set = \"off\"").unwrap_err(),
        "lint level of `if-set` in typst.toml must be \"allow\", \"warn\", or \"error\""
    );
    assert!(Config::from_manifest("[tool]\nlint = 1").is_err());
    assert!(Config::from_manifest("[package]\nname = \"x\"").is_ok());
}

#[test]
fn test_unreferenced_label() {
    let mut config = Config::default();
    config.set("unreferenced-label", Level::Warn).unwrap();
    let sources = [
        source("main.typ", "= Intro <intro>\n= End <end>\n#include \"ch.typ\""),
        source("ch.typ", "See @intro. <here>\n#show <here>: emph\n#ref(label(\"x\"))"),
    ];
    let main = sources[0].id();
    let lints = lint_project(&sources, main, &[], &config).lints;
    assert_eq!(found(&lints, &sources), [lint_found("unreferenced-label", "<end>")]);
    assert!(lint_project(&sources, main, &[], &Config::default()).lints.is_empty());
}

#[test]
fn test_compiler_warnings() {
    let sources = [source(
        "main.typ",
        "#text(font: \"Foo\")[A]\n#text(font: \"Bar\")[B] // @allow unknown-font",
    )];
    let span = |text: &str| {
        let offset = sources[0].text().find(text).unwrap();
        let node = typst_syntax::LinkedNode::new(sources[0].root())
            .leaf_at(offset + 1, typst_syntax::Side::After)
            .unwrap();
        node.span()
    };
    let warnings = [
        SourceDiagnostic::warning(span("\"Foo\""), "unknown font family: foo"),
        SourceDiagnostic::warning(span("\"Bar\""), "unknown font family: bar"),
        SourceDiagnostic::warning(Span::detached(), "something else"),
    ];
    let main = sources[0].id();
    let result = lint_project(&sources, main, &warnings, &Config::default());
    assert_eq!(found(&result.lints, &sources), [lint_found("unknown-font", "\"Foo\"")]);
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(result.warnings[0].message, "something else");

    let config = Config::from_manifest("[tool.lint]\nunknown-font = \"allow\"").unwrap();
    let result = lint_project(&sources, main, &warnings, &config);
    assert!(result.lints.is_empty());
    assert_eq!(result.warnings.len(), 1);
}

/// The texts that the `maybe-none` rule reports in a file.
fn maybe_none(text: &str) -> Vec<String> {
    lint(text)
        .into_iter()
        .filter(|(id, _)| *id == "maybe-none")
        .map(|(_, text)| text)
        .collect()
}

#[test]
fn test_maybe_none() {
    // Optional parameters and variables.
    assert_eq!(maybe_none("#let f(x: str?) = x.len()"), ["x"]);
    assert_eq!(maybe_none("#let f(x: int | none) = x.abs()"), ["x"]);
    assert_eq!(maybe_none("#let f(x: int?) = (x - 1, x * 2)"), ["x"]);
    assert_eq!(maybe_none("#let f(x: int?) = -x"), ["x"]);
    assert_eq!(maybe_none("#let f(x: int?) = x < 1"), ["x"]);
    assert_eq!(maybe_none("#let f(x: int?) = { x -= 1 }"), ["x"]);
    assert_eq!(maybe_none("#let f(n: int? = none) = n / 2"), ["n"]);
    assert_eq!(maybe_none("#let x: int? = calc.max(1)\n#(x * 2)"), ["x"]);
    assert_eq!(maybe_none("#let f(x: int?) = { let y = x; y * 2 }"), ["y"]);
    // Optional access.
    assert_eq!(maybe_none("#let f(d) = { let y = d?.a; y.b }"), ["y"]);
    assert_eq!(maybe_none("#let f(d) = (d?.a).b"), ["(d?.a)"]);
    assert_eq!(maybe_none("#let f(d) = d?.a * 2"), ["d?.a"]);
    // Each variable is reported once until it may be `none` again.
    assert_eq!(maybe_none("#let f(x: str?) = x.len() + x.len()"), ["x"]);
    assert_eq!(
        maybe_none("#let f(x: str?) = { x.len(); x = none; x.len() }"),
        ["x", "x"]
    );
    // Narrowing only lasts as long as the branch.
    assert_eq!(
        maybe_none("#let f(x: str?) = { if x != none { x.len() }; x.len() }"),
        ["x"]
    );
    assert_eq!(maybe_none("#let f(x: str?) = if x == none { x.len() }"), ["x"]);
    // A later iteration sees what an earlier one assigned.
    assert_eq!(
        maybe_none("#let f(d) = { let y = 1; for i in range(3) { y.abs(); y = d?.a } }"),
        ["y"]
    );
    // A closure sees the value it captures.
    assert_eq!(
        maybe_none("#let f(x: str?) = { let g() = x.len(); if x != none { g } }"),
        ["x"]
    );
}

#[test]
fn test_maybe_none_guarded() {
    for text in [
        "#let f(x: str?) = if x != none { x.len() }",
        "#let f(x: str?) = if none != x { x.len() }",
        "#let f(x: str?) = if x == none { 0 } else { x.len() }",
        "#let f(x: str?) = if not (x == none) { x.len() }",
        "#let f(x: str?) = if x is str { x.len() }",
        "#let f(x: str?) = if x is not none { x.len() }",
        "#let f(x: int?) = if x is int? { 0 } else { x * 2 }",
        "#let f(x: array?) = if x is (a, b) { x.len() }",
        "#let f(x: str?) = if x == \"a\" { x.len() }",
        "#let f(x: str?) = if type(x) == str { x.len() }",
        "#let f(x: str?) = x != none and x.len() > 0",
        "#let f(x: str?) = x == none or x.len() > 0",
        "#let f(x: str?, y: str?) = if x != none and y != none { x.len() + y.len() }",
        "#let f(x: str?) = { if x == none { return 0 }; x.len() }",
        "#let f(x: str?) = { if x == none { panic(\"no x\") }; x.len() }",
        "#let f(x: str?) = { if x == none { x = \"\" }; x.len() }",
        "#let f(x: str?) = { assert(x != none); x.len() }",
        "#let f(x: str?) = { assert.ne(x, none); x.len() }",
        "#let f(x: str?) = { x = \"a\"; x.len() }",
        "#let f(x: str?) = { if x == none { x = str(1) }; x.len() }",
        "#let f(x: str?) = { let y = 1; y = none; y.abs() }",
        "#let f(x: str?) = x?.len()",
        "#let f(x: str?) = (x ?? \"\").len()",
        "#let f(x: int?) = (x ?? 0) * 2",
        "#let f(x: int?) = x + 1",
        "#let f(x: int?) = { x += 1; x * 2 }",
        "#let f(d) = d?.a.b.c()",
        "#let f(x: str?) = match x { none => 0, v => v.len() }",
        "#let f(x: str?) = match x { v is str => v.len(), _ => 0 }",
        "#let f(x: str?) = match x { none => 0, _ => x.len() }",
        "#let f(x: str?) = { while x == none { x = g() }; x.len() }",
        "#let f(x: str?) = { for i in range(3) { if x == none { continue }; x.len() } }",
        "#let f(x: str?) = if x != none { () => x.len() }",
        "#let f(x: str?) = { let x = \"a\"; x.len() }",
        "#let f(x: str?) = { let g(x) = x.len(); g }",
        "#let x: int? = 5\n#(x * 2)",
        "#let f(x: any) = x.len()",
    ] {
        assert_eq!(maybe_none(text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn test_maybe_none_config() {
    let text = "#let f(x: str?) = x.len()\n#f(none)";
    assert_eq!(
        hints(text),
        ["check that it is not `none` first, or call the method with `?.`"]
    );
    assert_eq!(
        maybe_none(&format!("// @allow maybe-none\n{text}")),
        Vec::<String>::new()
    );
    assert_eq!(
        maybe_none("#let f(x: str?) = x.len() // @allow maybe-none"),
        Vec::<String>::new()
    );
    let config = Config::from_manifest("[tool.lint]\nmaybe-none = \"allow\"\n").unwrap();
    assert_eq!(lint_with(text, &config), []);
    let config = Config::from_manifest("[tool.lint]\nmaybe-none = \"error\"\n").unwrap();
    let main = source("main.typ", text);
    let lints = lint_file(&main, true, &config);
    assert_eq!(lints[0].diagnostic.severity, Severity::Error);
}

/// The texts and messages that the `non-exhaustive-match` rule reports.
fn non_exhaustive(text: &str) -> Vec<String> {
    let main = source("main.typ", text);
    lint_file(&main, true, &Config::default())
        .into_iter()
        .filter(|lint| lint.rule.id == "non-exhaustive-match")
        .map(|lint| lint.diagnostic.message.into())
        .collect()
}

#[test]
fn test_non_exhaustive_match() {
    let decl = "#enum test(first, second, third(x: int))\n";
    let check =
        |arms: &str| non_exhaustive(&format!("{decl}#match test.first {{ {arms} }}"));

    // Missing unit and field variants, in declaration order.
    assert_eq!(
        check("test.first => 1, test.third(x) => x"),
        ["`match` has no arm for `test.second`"]
    );
    assert_eq!(
        check("test.second => 1"),
        ["`match` has no arms for `test.first` and `test.third(..)`"]
    );
    assert_eq!(
        check("test.first => 1"),
        ["`match` has no arms for `test.second` and `test.third(..)`"]
    );

    // All variants handled, with alternatives and any binding of the fields.
    assert_eq!(check("test.first | test.second => 1, test.third(..) => 2"), [""; 0]);
    assert_eq!(
        check("(test.first) => 1, test.second => 2, test.third(x: y) => y"),
        [""; 0]
    );
    assert_eq!(check("test.first => 1, test.second => 2, test.third(_) => 3"), [""; 0]);

    // Catch-all arms and type patterns.
    assert_eq!(check("test.first => 1, _ => 2"), [""; 0]);
    assert_eq!(check("test.first => 1, other => other"), [""; 0]);
    assert_eq!(check("t is test => 1"), [""; 0]);
    assert_eq!(check("t is test? => 1"), [""; 0]);
    assert_eq!(check("test.first => 1, t is (test.second | test.third) => 2"), [""; 0]);
    assert_eq!(
        check("test.first => 1, t is test.third => 2"),
        ["`match` has no arm for `test.second`"]
    );

    // Guarded arms and arms that only match some instances handle nothing.
    assert_eq!(
        check("test.first => 1, test.second if true => 2, test.third(..) => 3"),
        ["`match` has no arm for `test.second`"]
    );
    assert_eq!(
        check("test.first => 1, test.second => 2, test.third(1) => 3"),
        ["`match` has no arm for `test.third(..)`"]
    );
    assert_eq!(
        check("test.first | test.second => 1, test.third(x is str) => 3"),
        ["`match` has no arm for `test.third(..)`"]
    );
    assert_eq!(
        check("_ if false => 0, test.first | test.second => 1"),
        ["`match` has no arm for `test.third(..)`"]
    );
    // A field variant is not handled by comparing with it.
    assert_eq!(
        check("test.first | test.second => 1, test.third => 3"),
        ["`match` has no arm for `test.third(..)`"]
    );
}

#[test]
fn test_non_exhaustive_match_scopes() {
    // The enum is hoisted, so a function before it can match on it.
    assert_eq!(
        non_exhaustive(
            "#let f(l) = match l { test.first => 1 }\n#enum test(first, second)"
        ),
        ["`match` has no arm for `test.second`"]
    );
    // A method in the enum's own body.
    assert_eq!(
        non_exhaustive(
            "#enum test(first, second, third(x: int)) {\n  \
             let color(l) = match l { test.first => red, test.second => blue }\n}"
        ),
        ["`match` has no arm for `test.third(..)`"]
    );
    // An enum in a nested block, and one that is shadowed.
    assert_eq!(
        non_exhaustive("#{\n  enum e(a, b)\n  match e.a { e.a => 1 }\n}"),
        ["`match` has no arm for `e.b`"]
    );
    assert_eq!(
        non_exhaustive("#enum e(a, b)\n#let f(e) = match 1 { e.a => 1 }"),
        [""; 0]
    );
    assert_eq!(non_exhaustive("#{ enum e(a, b) }\n#match x { e.a => 1 }"), [""; 0]);
}

#[test]
fn test_non_exhaustive_match_show_rule() {
    // A show rule only receives instances of variants with fields.
    let decl = "#enum s(circle(r: length), square(a: length), dot) {\n  ";
    assert_eq!(
        non_exhaustive(&format!(
            "{decl}show: it => match it {{ s.circle(r) => r, s.square(a) => a }}\n}}"
        )),
        [""; 0]
    );
    assert_eq!(
        non_exhaustive(&format!("{decl}show: it => match it {{ s.circle(r) => r }}\n}}")),
        ["`match` has no arm for `s.square(..)`"]
    );
    assert_eq!(
        non_exhaustive(&format!(
            "{decl}}}\n#show s: it => match it {{ s.circle(r) => r }}"
        )),
        ["`match` has no arm for `s.square(..)`"]
    );
    // Other show rules receive some of the instances, or other content.
    assert_eq!(
        non_exhaustive(&format!(
            "{decl}}}\n#show s.circle: it => match it {{ s.circle(r) => r }}"
        )),
        [""; 0]
    );
    assert_eq!(
        non_exhaustive(&format!(
            "{decl}}}\n#show: it => match it {{ s.circle(r) => r }}"
        )),
        [""; 0]
    );
    // Elsewhere, a variant without fields may arrive.
    assert_eq!(
        non_exhaustive(&format!(
            "{decl}let f(it) = match it {{ s.circle(r) => r, s.square(a) => a }}\n}}"
        )),
        ["`match` has no arm for `s.dot`"]
    );
}

#[test]
fn test_non_exhaustive_match_unclear() {
    // Matches over other values.
    assert_eq!(non_exhaustive("#match 1 { 1 => 1, 2 => 2 }"), [""; 0]);
    assert_eq!(non_exhaustive("#enum e(a, b)\n#match 1 { e.a => 1 }"), [""; 0]);
    assert_eq!(non_exhaustive("#match x { align.left => 1 }"), [""; 0]);
    assert_eq!(
        non_exhaustive("#type p(x)\n#enum e(a, b)\n#match x { p(y) => y, (a, b) => 1 }"),
        [""; 0]
    );
    // Enums imported from elsewhere are skipped.
    assert_eq!(non_exhaustive("#import \"a.typ\": e\n#match x { e.a => 1 }"), [""; 0]);
    // Arms that refer to two enums, or to something that may hold a variant.
    let decls = "#enum e(a, b)\n#enum f(a, b)\n#let d = (a: e.b)\n";
    assert_eq!(
        non_exhaustive(&format!("{decls}#match x {{ e.a => 1, f.a => 2 }}")),
        [""; 0]
    );
    assert_eq!(
        non_exhaustive(&format!("{decls}#match x {{ e.a => 1, d.a => 2 }}")),
        [""; 0]
    );
    assert_eq!(
        non_exhaustive(&format!("{decls}#match x {{ e.a => 1, c is content => 2 }}")),
        [""; 0]
    );
    assert_eq!(
        non_exhaustive(&format!("{decls}#match x {{ e.a => 1, e.label => 2 }}")),
        [""; 0]
    );
    // Literals never match a variant.
    assert_eq!(
        non_exhaustive(&format!("{decls}#match x {{ e.a => 1, \"b\" | 2 | none => 2 }}")),
        ["`match` has no arm for `e.b`"]
    );
    // A guarded arm with an unclear pattern does not matter.
    assert_eq!(
        non_exhaustive(&format!("{decls}#match x {{ e.a => 1, d.a if true => 2 }}")),
        ["`match` has no arm for `e.b`"]
    );
}

#[test]
fn test_non_exhaustive_match_config() {
    let text = "#enum e(a, b)\n#match e.a { e.a => 1 }";
    assert_eq!(lint(text), [lint_found("non-exhaustive-match", "match")]);
    assert_eq!(
        hints(text),
        [
            "the `match` fails when this variant arrives",
            "add an arm for it, or a `_ => ..` arm"
        ]
    );
    assert_eq!(
        lint("#enum e(a, b)\n// @allow non-exhaustive-match\n#match e.a { e.a => 1 }"),
        []
    );
    assert_eq!(
        lint("#enum e(a, b)\n#match e.a { e.a => 1 } // @allow non-exhaustive-match"),
        []
    );
    let config =
        Config::from_manifest("[tool.lint]\nnon-exhaustive-match = \"allow\"\n").unwrap();
    assert_eq!(lint_with(text, &config), []);
    let config =
        Config::from_manifest("[tool.lint]\nnon-exhaustive-match = \"error\"\n").unwrap();
    let main = source("main.typ", text);
    let lints = lint_file(&main, true, &config);
    assert_eq!(lints[0].diagnostic.severity, Severity::Error);
}

#[test]
fn test_match_without_subject() {
    let text = "#let n = 2\n#match { n > 1 => \"big\", n > 0 => \"small\" }";
    assert_eq!(lint(text), []);
    assert_eq!(lint("#let n = 2\n#match { n > 1 => n, _ => none }"), []);
    assert_eq!(lint("#let x = none\n#match { x == none => 0, _ => x.len() }"), []);
}

#[test]
fn test_interpolation_uses_binding() {
    assert_eq!(lint("#{ let x = 1; let s = \"a \\(x) b\"; s }"), []);
    assert_eq!(
        lint("#{ let x = 1; let s = \"a b\"; s }"),
        [lint_found("unused-binding", "x")]
    );
}
