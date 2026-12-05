use std::ops::Range;

use ecow::EcoString;
use serde::{Deserialize, Serialize};
use typst::syntax::ast::AstNode;
use typst::syntax::{LinkedNode, Side, Source, SyntaxKind, ast};

use crate::IdeWorld;
use crate::signature::{Signature, SignatureParam};

/// The signature of the function whose argument list the cursor is in, with
/// the parameter the cursor is at.
///
/// Works for calls, method calls, and set rules, with the innermost call
/// winning when calls are nested. The function may be built-in, defined in
/// Typst, or a type declared with `type`. A definition in the same file is
/// read from syntax, so this also works in dead code.
pub fn signature_help(
    world: &dyn IdeWorld,
    source: &Source,
    cursor: usize,
) -> Option<SignatureHelp> {
    let leaf = LinkedNode::new(source.root()).leaf_at(cursor, Side::Before)?;
    call_at(world, &leaf, cursor).or_else(|| {
        // The whitespace after an unclosed argument list is not part of it.
        leaf.kind()
            .is_trivia()
            .then(|| call_at(world, &leaf.prev_leaf()?, cursor))
            .flatten()
    })
}

/// The signature of a function, as shown while typing its arguments.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SignatureHelp {
    /// The name of the function, or the callee as written if it has none.
    pub callee: EcoString,
    /// The signature for display, like `area(b: length, h: float) -> length`.
    pub label: EcoString,
    /// The parameters, in definition order. For a set rule, only the settable
    /// ones. For a method call, without the one that takes the target.
    pub params: Vec<SignatureHelpParam>,
    /// The declared return type, or the types a built-in function returns.
    /// For a type declared with `type`, this is the type itself.
    pub returns: Option<EcoString>,
    /// The index in `params` of the parameter the cursor is at, if any.
    pub active: Option<usize>,
    /// The function's documentation.
    pub docs: Option<EcoString>,
}

/// A parameter in a [`SignatureHelp`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SignatureHelpParam {
    /// The parameter's name. Destructuring parameters and unnamed sinks have
    /// none.
    pub name: Option<EcoString>,
    /// The declared type, as written in the type hint or doc comment, or the
    /// types a built-in function accepts, like `length | auto`.
    pub ty: Option<EcoString>,
    /// The default value, as written or as its representation.
    pub default: Option<EcoString>,
    /// Whether the parameter is positional, including a sink.
    pub positional: bool,
    /// Whether the parameter is named.
    pub named: bool,
    /// Whether the parameter collects the remaining arguments.
    pub variadic: bool,
    /// Whether the parameter must be given.
    pub required: bool,
    /// The parameter's documentation.
    pub docs: Option<EcoString>,
    /// The byte range of the parameter in the signature's `label`.
    pub label_range: Range<usize>,
}

/// The signature help for the innermost call around `node` whose argument
/// list contains the cursor.
fn call_at(
    world: &dyn IdeWorld,
    node: &LinkedNode,
    cursor: usize,
) -> Option<SignatureHelp> {
    let mut ancestor = node.clone();
    loop {
        if ancestor.is::<ast::Args>()
            && let Some(slot) = slot_at(&ancestor, cursor)
            && let Some(call) = ancestor.parent()
        {
            let (callee, set) = match call.cast::<ast::Expr>()? {
                ast::Expr::FuncCall(call) => (call.callee(), false),
                ast::Expr::SetRule(set) => (set.target(), true),
                _ => return None,
            };
            let callee = call.find(callee.span())?;
            let signature = Signature::of_callee(world, &callee)?;
            return Some(help(signature, &callee, set, slot));
        }
        ancestor = ancestor.parent()?.clone();
    }
}

/// The argument that the cursor is at in an argument list.
enum Slot {
    /// A named argument.
    Named(EcoString),
    /// A positional argument with the given index among the positional
    /// arguments, unknown after a spread argument. If the argument is a name
    /// whose end the cursor is at, that name may be the start of a named
    /// argument being typed.
    Positional { index: Option<usize>, typing: Option<EcoString> },
    /// A spread argument.
    Spread,
}

/// Determines which argument of the argument list `args` the cursor is at, if
/// it is in the list: in the parentheses or in a trailing content block.
fn slot_at(args: &LinkedNode, cursor: usize) -> Option<Slot> {
    let mut children = args.children().peekable();

    // The first argument between each pair of top-level commas in the
    // parentheses, which may be unclosed.
    let mut groups: Vec<Option<LinkedNode>> = vec![];
    let mut commas_before = 0;
    let mut inside = false;
    let open_paren = |child: &LinkedNode| {
        child.kind() == SyntaxKind::LeftParen
            || (child.kind().is_error() && child.get().full_text() == "(")
    };
    if let Some(open) = children.next_if(open_paren) {
        let mut close = None;
        let mut current = None;
        for child in children.by_ref() {
            match child.kind() {
                SyntaxKind::RightParen => {
                    close = Some(child.offset());
                    break;
                }
                SyntaxKind::Comma => {
                    commas_before += usize::from(child.offset() < cursor);
                    groups.push(current.take());
                }
                _ if child.is::<ast::Arg>() => {
                    current.get_or_insert(child);
                }
                _ => {}
            }
        }
        groups.push(current);
        inside = cursor > open.offset() && close.is_none_or(|close| cursor <= close);
    }

    // The index of the next positional argument after the given groups,
    // unknown after a spread argument.
    let positional = |groups: &[Option<LinkedNode>]| {
        groups
            .iter()
            .flatten()
            .try_fold(0, |n, arg| match arg.cast::<ast::Arg>() {
                Some(ast::Arg::Pos(_)) => Some(n + 1),
                Some(ast::Arg::Spread(_)) => None,
                _ => Some(n),
            })
    };

    if inside {
        let index = positional(&groups[..commas_before]);
        let arg = groups.get(commas_before).cloned().flatten();
        return Some(match arg.as_ref().and_then(|arg| arg.cast::<ast::Arg>()) {
            Some(ast::Arg::Named(named)) => Slot::Named(named.name().get().clone()),
            Some(ast::Arg::Spread(_)) => Slot::Spread,
            Some(ast::Arg::Pos(ast::Expr::Ident(ident)))
                if arg.as_ref().is_some_and(|arg| arg.range().end == cursor) =>
            {
                Slot::Positional { index, typing: Some(ident.get().clone()) }
            }
            _ => Slot::Positional { index, typing: None },
        });
    }

    // Trailing content blocks are positional arguments after the ones in the
    // parentheses.
    let index = positional(&groups);
    let blocks = children.filter(|child| child.kind() == SyntaxKind::ContentBlock);
    blocks.enumerate().find_map(|(i, block)| {
        let close = block
            .children()
            .next_back()
            .filter(|c| c.kind() == SyntaxKind::RightBracket);
        let inside =
            cursor > block.offset() && close.is_none_or(|close| cursor <= close.offset());
        inside.then(|| Slot::Positional { index: index.map(|n| n + i), typing: None })
    })
}

/// Builds the signature help for a call with the cursor at `slot`.
fn help(
    signature: Signature,
    callee: &LinkedNode,
    set: bool,
    slot: Slot,
) -> SignatureHelp {
    let params: Vec<_> = signature
        .params
        .iter()
        .filter(|param| !set || param.settable)
        .collect();
    let active = active_param(&params, slot);

    let callee = signature.name.clone().unwrap_or_else(|| callee.get().full_text());
    let mut label = callee.clone();
    label.push('(');
    let mut help_params = vec![];
    for (i, param) in params.iter().enumerate() {
        if i > 0 {
            label.push_str(", ");
        }
        let start = label.len();
        label.push_str(&param.label());
        help_params.push(SignatureHelpParam {
            name: param.name.clone(),
            ty: param.ty.clone(),
            default: param.default.clone(),
            positional: param.positional,
            named: param.named,
            variadic: param.variadic,
            required: param.required,
            docs: param.docs.as_ref().map(|docs| docs.text().into()),
            label_range: start..label.len(),
        });
    }
    label.push(')');
    if let Some(returns) = &signature.returns {
        label.push_str(" -> ");
        label.push_str(returns);
    }

    SignatureHelp {
        callee,
        label,
        params: help_params,
        returns: signature.returns,
        active,
        docs: signature.docs.map(|docs| docs.text().into()),
    }
}

/// The index of the parameter that the argument at `slot` goes to.
///
/// A named argument goes to the parameter of its name. A name being typed in
/// place of an argument goes to the first named parameter it starts. Any other
/// argument goes to the next positional parameter, or else to the argument
/// sink. After a spread argument, that is unknown.
fn active_param(params: &[&SignatureParam], slot: Slot) -> Option<usize> {
    let named = |pred: &dyn Fn(&str) -> bool| {
        params
            .iter()
            .position(|param| param.named && param.name.as_deref().is_some_and(pred))
    };

    match slot {
        Slot::Named(name) => named(&|param| param == name),
        Slot::Spread => None,
        Slot::Positional { index, typing } => {
            if let Some(typing) = typing
                && let Some(i) = named(&|param| param.starts_with(typing.as_str()))
                && !params[i].positional
            {
                return Some(i);
            }

            let index = index?;
            params
                .iter()
                .enumerate()
                .filter(|(_, param)| param.positional && !param.variadic)
                .nth(index)
                .or_else(|| params.iter().enumerate().find(|(_, param)| param.variadic))
                .map(|(i, _)| i)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SignatureHelp, signature_help};
    use crate::tests::TestWorld;

    /// The marker for the cursor in test documents.
    const CURSOR: char = '‸';

    #[track_caller]
    fn test(text: &str) -> Option<SignatureHelp> {
        let cursor = text.find(CURSOR).expect("cursor marker");
        let world = TestWorld::new(&text.replace(CURSOR, ""));
        signature_help(&world, &world.main, cursor)
    }

    #[track_caller]
    fn active(text: &str) -> Option<usize> {
        test(text).expect("signature help").active
    }

    #[track_caller]
    fn active_name(text: &str) -> Option<String> {
        let help = test(text).expect("signature help");
        help.active
            .map(|i| help.params[i].name.as_deref().unwrap_or("_").into())
    }

    const AREA: &str = "#let area(\n  /// The base.\n  _ b: length,\n  h: float = 1.0,\n  \
                        unit: \"pt\" | \"cm\" = \"pt\",\n) -> length = b * h\n";

    #[test]
    fn test_signature_help_user_function() {
        let help = test(&format!("// The area.\n{AREA}#area(‸)")).unwrap();
        assert_eq!(help.callee, "area");
        assert_eq!(
            help.label,
            "area(_ b: length, h: float = 1.0, unit: \"pt\" | \"cm\" = \"pt\") -> length"
        );
        assert_eq!(help.returns.as_deref(), Some("length"));
        assert_eq!(help.active, Some(0));
        assert_eq!(help.docs.as_deref(), Some("The area."));

        let names: Vec<_> = help.params.iter().map(|p| p.name.as_deref()).collect();
        assert_eq!(names, [Some("b"), Some("h"), Some("unit")]);
        let ranges: Vec<_> = help
            .params
            .iter()
            .map(|p| &help.label[p.label_range.clone()])
            .collect();
        assert_eq!(
            ranges,
            ["_ b: length", "h: float = 1.0", "unit: \"pt\" | \"cm\" = \"pt\""]
        );

        let [b, h, unit] = help.params.as_slice() else { panic!() };
        assert!(b.positional && b.named && b.required && !b.variadic);
        assert_eq!(b.ty.as_deref(), Some("length"));
        assert_eq!(b.default, None);
        assert_eq!(b.docs.as_deref(), Some("The base."));
        assert!(h.named && !h.positional && !h.required);
        assert_eq!(h.default.as_deref(), Some("1.0"));
        assert_eq!(unit.ty.as_deref(), Some("\"pt\" | \"cm\""));
    }

    #[test]
    fn test_signature_help_function_types() {
        let def = "#let apply(_ f: (int, str) -> bool, _ g: int -> int -> int) -> bool = true\n";
        let label = "apply(_ f: (int, str) -> bool, _ g: int -> int -> int) -> bool";
        assert_eq!(test(&format!("{def}#apply(‸)")).unwrap().label, label);
        assert_eq!(test(&format!("{def}#if false {{ apply(‸) }}")).unwrap().label, label);
    }

    #[test]
    fn test_signature_help_optional_param() {
        let help = test("#let f(_ name: str, _ age: int?) = name\n#f(‸)").unwrap();
        let [name, age] = help.params.as_slice() else { panic!() };
        assert!(name.positional && name.named && name.required);
        assert!(age.positional && age.named && !age.required);
        assert_eq!(
            active("#let f(_ name: str, _ age: int?) = name\n#f(age: ‸)"),
            Some(1)
        );
    }

    #[test]
    fn test_signature_help_named_typed_param() {
        let help =
            test("#let f(name: str, age: int?, n: int = 1) = name\n#f(‸)").unwrap();
        assert_eq!(help.label, "f(name: str, age: int?, n: int = 1)");
        let [name, age, n] = help.params.as_slice() else { panic!() };
        assert!(!name.positional && name.named && name.required);
        assert!(!age.positional && age.named && !age.required);
        assert!(!n.positional && n.named && !n.required);
        assert_eq!(help.active, None);
        assert_eq!(active("#let f(name: str, age: int?) = name\n#f(age: ‸)"), Some(1));
    }

    #[test]
    fn test_signature_help_typst_edition() {
        let help = test("// @edition typst\n#let f(a, key: 1) = a\n#f(‸)").unwrap();
        assert_eq!(help.label, "f(a, key = 1)");
        let [a, key] = help.params.as_slice() else { panic!() };
        assert!(a.positional && !a.named && a.required);
        assert!(key.named && !key.required);
        assert_eq!(key.default.as_deref(), Some("1"));
    }

    #[test]
    fn test_signature_help_active_param() {
        // Positional by the number of commas, named by the name.
        assert_eq!(active(&format!("{AREA}#area(1pt‸)")), Some(0));
        assert_eq!(active(&format!("{AREA}#area(1pt, ‸)")), None);
        assert_eq!(active(&format!("{AREA}#area(1pt, unit: ‸)")), Some(2));
        assert_eq!(active(&format!("{AREA}#area(h: 2.0, ‸)")), Some(0));
        assert_eq!(active(&format!("{AREA}#area(h: 2.0, 1pt‸)")), Some(0));
        assert_eq!(active(&format!("{AREA}#area(h: 2.0‸, 1pt)")), Some(1));
        assert_eq!(active(&format!("{AREA}#area(‸1pt, h: 2.0)")), Some(0));

        // A name being typed goes to the named parameter it starts.
        assert_eq!(active(&format!("{AREA}#area(1pt, un‸)")), Some(2));
        assert_eq!(active(&format!("{AREA}#area(1pt, h‸)")), Some(1));

        // A spread leaves it unknown.
        assert_eq!(active(&format!("{AREA}#area(..args, ‸)")), None);

        // Sinks take the remaining positional arguments.
        let sink = "#let f(a, ..rest, key = 1) = none\n";
        assert_eq!(
            active_name(&format!("{sink}#f(1, 2, 3, ‸)")).as_deref(),
            Some("rest")
        );
        assert_eq!(active_name(&format!("{sink}#f(1, ke‸)")).as_deref(), Some("key"));
    }

    #[test]
    fn test_signature_help_outside_args() {
        assert_eq!(test(&format!("{AREA}#area(1pt)‸")), None);
        assert_eq!(test(&format!("{AREA}#area‸(1pt)")), None);
        assert_eq!(test(&format!("{AREA}#ar‸ea(1pt)")), None);
    }

    #[test]
    fn test_signature_help_unclosed() {
        let help = test(&format!("{AREA}#area(1pt, ‸")).unwrap();
        assert_eq!(help.callee, "area");
        assert_eq!(help.active, None);
        assert_eq!(active(&format!("{AREA}#{{ area(1pt, h: ‸")), Some(1));
        assert_eq!(active(&format!("{AREA}#area(‸")), Some(0));
    }

    #[test]
    fn test_signature_help_dead_code() {
        let help = test(&format!("{AREA}#if false {{ area(1pt, h: ‸) }}")).unwrap();
        assert_eq!(
            help.label,
            "area(_ b: length, h: float = 1.0, unit: \"pt\" | \"cm\" = \"pt\") -> length"
        );
        assert_eq!(help.active, Some(1));
        assert_eq!(help.params[0].docs.as_deref(), Some("The base."));

        // In the body of a function that is never called.
        let text = format!("{AREA}#let g(x) = area(x, ‸)");
        assert_eq!(test(&text).unwrap().callee, "area");
    }

    #[test]
    fn test_signature_help_nested_calls() {
        let help = test(&format!("{AREA}#area(calc.pow(2, ‸), h: 1.0)")).unwrap();
        assert_eq!(help.callee, "pow");
        assert_eq!(help.active, Some(1));

        let help = test(&format!("{AREA}#area(calc.pow(2, 3), ‸)")).unwrap();
        assert_eq!(help.callee, "area");

        let help = test(&format!("{AREA}#area(calc.pow(2, 3)‸, h: 1.0)")).unwrap();
        assert_eq!(help.callee, "area");
        assert_eq!(help.active, Some(0));
    }

    #[test]
    fn test_signature_help_builtin() {
        let help = test("#rect(width: 1pt, ‸)").unwrap();
        assert_eq!(help.callee, "rect");
        assert_eq!(help.returns.as_deref(), Some("content"));
        let width = help
            .params
            .iter()
            .find(|p| p.name.as_deref() == Some("width"))
            .unwrap();
        assert_eq!(width.ty.as_deref(), Some("relative | auto"));
        assert_eq!(width.default.as_deref(), Some("auto"));
        assert!(width.docs.as_deref().unwrap().starts_with("The rectangle's width"));
        assert_eq!(active_name("#rect(width: 1pt, ‸)").as_deref(), Some("body"));
        assert_eq!(active_name("#rect(fi‸)").as_deref(), Some("fill"));
        assert_eq!(active_name("#rect(fill: red, stroke: ‸)").as_deref(), Some("stroke"));
    }

    #[test]
    fn test_signature_help_set_rule() {
        let help = test("#set text(‸)").unwrap();
        assert_eq!(help.callee, "text");
        assert!(help.params.iter().all(|p| p.name.as_deref() != Some("body")));
        assert_eq!(active_name("#set text(size: ‸)").as_deref(), Some("size"));

        let ty = "#type meldung(_ text: str, art: \"info\" | \"fehler\" = \"info\")\n";
        let help = test(&format!("{ty}#set meldung(art: ‸)")).unwrap();
        assert_eq!(
            help.label,
            "meldung(art: \"info\" | \"fehler\" = \"info\") -> meldung"
        );
        assert_eq!(help.active, Some(0));
    }

    #[test]
    fn test_signature_help_content_block() {
        assert_eq!(active_name("#rect(width: 1pt)[‸]").as_deref(), Some("body"));
        let ty = "#type karte(_ titel: str, _ inhalt: content)\n";
        assert_eq!(
            active_name(&format!("{ty}#karte(\"a\")[‸]")).as_deref(),
            Some("inhalt")
        );
        assert_eq!(active_name(&format!("{ty}#karte[‸][b]")).as_deref(), Some("titel"));
        assert_eq!(active_name(&format!("{ty}#karte[a][‸]")).as_deref(), Some("inhalt"));

        // A call in the block wins.
        let help = test(&format!("{ty}#karte(\"a\")[#rect(‸)]")).unwrap();
        assert_eq!(help.callee, "rect");
    }

    #[test]
    fn test_signature_help_type_decl_constructor() {
        let ty = "#type punkt(_ x: int, y: int = 0)\n";
        let help = test(&format!("{ty}#punkt(1, ‸)")).unwrap();
        assert_eq!(help.label, "punkt(_ x: int, y: int = 0) -> punkt");
        assert_eq!(help.returns.as_deref(), Some("punkt"));
        assert_eq!(help.active, None);
        assert_eq!(active(&format!("{ty}#if false {{ punkt(1, y: ‸) }}")), Some(1));
    }

    #[test]
    fn test_signature_help_type_decl_hoisted() {
        let help =
            test("#let f() = punkt(1, ‸)\n#type punkt(_ x: int, y: int = 0)").unwrap();
        assert_eq!(help.label, "punkt(_ x: int, y: int = 0) -> punkt");
    }

    #[test]
    fn test_signature_help_method() {
        let help = test("#\"a,b\".split(‸)").unwrap();
        assert_eq!(help.callee, "split");
        assert!(help.params.iter().all(|p| p.name.as_deref() != Some("self")));
        assert_eq!(help.active, Some(0));

        // A function's method and a function in a module.
        assert_eq!(test("#text.with(‸)").unwrap().callee, "with");
        assert_eq!(test("#calc.pow(‸)").unwrap().params.len(), 2);

        let ty = "#type punkt(_ x: int, _ y: int) {\n  \
                  let verschoben(p, _ dx: int, dy: int = 0) -> punkt = \
                  punkt(p.x + dx, p.y + dy)\n}\n";
        let help = test(&format!("{ty}#punkt(1, 2).verschoben(‸)")).unwrap();
        assert_eq!(help.label, "verschoben(_ dx: int, dy: int = 0) -> punkt");
        assert_eq!(help.active, Some(0));

        // An instance by its type hint, in a function that is never called.
        let text = format!("{ty}#let f(_ q: punkt) = q.verschoben(1, dy: ‸)");
        let help = test(&text).unwrap();
        assert_eq!(help.label, "verschoben(_ dx: int, dy: int = 0) -> punkt");
        assert_eq!(help.active, Some(1));
    }

    #[test]
    fn test_signature_help_enum_decl() {
        let art = "#enum art(info, fehler) {\n  \
                   let ernst(a, stufe: int = 0) -> bool = a != art.info\n}\n";
        let help = test(&format!("{art}#let f(_ n: int, _ a: art?) = a\n#f(‸)")).unwrap();
        assert_eq!(help.label, "f(_ n: int, _ a: art?)");

        let help = test(&format!("{art}#art.fehler.ernst(‸)")).unwrap();
        assert_eq!(help.label, "ernst(stufe: int = 0) -> bool");

        // A variant by its type hint, in a function that is never called.
        let text = format!("{art}#let g(_ a: art) = a.ernst(‸)");
        assert_eq!(test(&text).unwrap().label, "ernst(stufe: int = 0) -> bool");
    }

    const FORM: &str = "#enum form(\n  /// A circle.\n  kreis(_ r: length),\n  \
                        rechteck(_ b: length, h: length = 1cm),\n  leer,\n) {\n  \
                        let skaliert(f, faktor: float = 1.0) -> form = f\n}\n";

    #[test]
    fn test_signature_help_enum_decl_variant() {
        let help = test(&format!("{FORM}#form.rechteck(1pt, ‸)")).unwrap();
        assert_eq!(help.callee, "form.rechteck");
        assert_eq!(help.label, "form.rechteck(_ b: length, h: length = 1cm) -> form");
        assert_eq!(active(&format!("{FORM}#form.rechteck(1pt, h: ‸)")), Some(1));

        let help = test(&format!("{FORM}#form.kreis(‸)")).unwrap();
        assert_eq!(help.docs.as_deref(), Some("A circle."));

        // In a function that is never called.
        let text = format!("{FORM}#let g(x) = form.rechteck(x, h: ‸)");
        assert_eq!(active(&text), Some(1));

        // A method on an instance, also by its type hint.
        let help = test(&format!("{FORM}#form.kreis(1pt).skaliert(‸)")).unwrap();
        assert_eq!(help.label, "skaliert(faktor: float = 1.0) -> form");
        let text = format!("{FORM}#let g(_ k: form.kreis) = k.skaliert(‸)");
        assert_eq!(test(&text).unwrap().label, "skaliert(faktor: float = 1.0) -> form");
    }
}
