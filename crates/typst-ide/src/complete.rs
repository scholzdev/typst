use std::cmp::Reverse;
use std::collections::BTreeMap;

use comemo::Track;
use ecow::{EcoString, eco_format};
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use typst::foundations::{
    Arg, Args, AsOutput, AutoValue, CastInfo, Content, Context, CustomElem, Dict, Func,
    Label, NoneValue, Output, ParamInfo, Pattern, Repr, Scope, SilentBindingGuard, Str,
    StyleChain, Styles, Type, Value, WorldBindingExt, fields_on, repr,
};
use typst::layout::{Alignment, Dir};
use typst::syntax::Spanned;
use typst::syntax::ast::AstNode;
use typst::syntax::{
    LinkedNode, Side, Source, Span, SyntaxKind, SyntaxMode, VirtualPath, ast,
    is_id_continue, is_id_start, is_ident,
};
use typst::text::{FontFlags, RawElem};
use typst::visualize::Color;
use typst_eval::is_mutating_method;
use unscanny::Scanner;

use crate::analyze::{
    analyze_expr_with_fallback, analyze_hint_types, analyze_instance_types,
    analyze_static, definition, definition_body, is_caught_error, literal_value,
    owning_definition,
};
use crate::docs::{find_binding_docs, find_param_docs, find_value_docs};
use crate::signature::{Accepted, Signature, SignatureParam};
use crate::utils::{
    check_value_recursively, globals, summarize_font_family, with_engine,
};
use crate::{IdeWorld, analyze_expr, analyze_import, analyze_labels, named_items};

/// Autocomplete a cursor position in a source file.
///
/// Returns the position from which the completions apply and a list of
/// completions.
///
/// When `explicit` is `true`, the user requested the completion by pressing
/// control and space or something similar.
///
/// Passing an `output` (from a previous compilation) is optional, but enhances
/// the autocompletions. Label completions, for instance, are only generated
/// when the document is available.
pub fn autocomplete(
    world: &dyn IdeWorld,
    output: Option<impl AsOutput>,
    source: &Source,
    cursor: usize,
    explicit: bool,
) -> Option<(usize, Vec<Completion>)> {
    let leaf = LinkedNode::new(source.root()).leaf_at(cursor, Side::Before)?;
    let mut ctx = CompletionContext::new(
        world,
        output.as_ref().map(|v| v.as_output()),
        source,
        &leaf,
        cursor,
        explicit,
    );

    if complete_lint_ids(&mut ctx) {
        return Some((ctx.from, ctx.completions));
    }

    // Getting the syntax mode also ensures we are not in a comment.
    let mode = ctx.leaf.mode_after()?;

    _ = complete_field_accesses(&mut ctx)
        || complete_open_labels(&mut ctx)
        || complete_imports(&mut ctx)
        || complete_rules(&mut ctx)
        || complete_type_hints(&mut ctx)
        || complete_params(&mut ctx)
        // Only attempt the general completions after the more specific ones.
        || match mode {
            SyntaxMode::Markup => complete_markup(&mut ctx),
            SyntaxMode::Math => complete_math(&mut ctx),
            SyntaxMode::Code => complete_code(&mut ctx),
        };

    Some((ctx.from, ctx.completions))
}

/// An autocompletion option.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Completion {
    /// The kind of item this completes to.
    pub kind: CompletionKind,
    /// The label the completion is shown with.
    pub label: EcoString,
    /// The completed version of the input, possibly described with snippet
    /// syntax like `${lhs} + ${rhs}`.
    ///
    /// Should default to the `label` if `None`.
    pub apply: Option<EcoString>,
    /// An optional short description, at most one sentence.
    pub detail: Option<EcoString>,
}

/// A kind of item that can be completed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompletionKind {
    /// A syntactical structure.
    Syntax,
    /// A function.
    Func,
    /// A type.
    Type,
    /// A function parameter.
    Param,
    /// A constant.
    Constant,
    /// A file path.
    Path,
    /// A package.
    Package,
    /// A label.
    Label,
    /// A font family.
    Font,
    /// A symbol.
    Symbol(EcoString),
}

/// Complete the rule ids in a comment that silences lints:
/// "// @allow |", "// @allow if-set, sh|".
fn complete_lint_ids(ctx: &mut CompletionContext) -> bool {
    if ctx.leaf.kind() != SyntaxKind::LineComment {
        return false;
    }
    let text = ctx.leaf.leaf_text();
    let comment = &text[..ctx.cursor - ctx.leaf.offset()];
    let Some(ids) = comment
        .strip_prefix("//")
        .map(str::trim_start)
        .and_then(|rest| rest.strip_prefix("@allow"))
        .filter(|ids| ids.starts_with(char::is_whitespace))
    else {
        return false;
    };

    let typed =
        ids.len() - ids.trim_end_matches(|c: char| c.is_alphanumeric() || c == '-').len();
    let listed: Vec<_> = ids.split([',', ' ']).map(str::trim).collect();
    ctx.from = ctx.cursor - typed;
    for rule in typst_lint::RULES {
        if !listed[..listed.len() - 1].contains(&rule.id) {
            ctx.completions.push(Completion {
                kind: CompletionKind::Constant,
                label: rule.id.into(),
                apply: None,
                detail: Some(rule.summary().into()),
            });
        }
    }
    true
}

/// Complete types where the syntax expects one: after the colon of a type
/// hint, after `->`, after `is` and after the `|` of a union, as in
/// "(x: |)", "-> |", "x is |" and "x: int | |".
fn complete_type_hints(ctx: &mut CompletionContext) -> bool {
    let (introducer, from) = match ctx.leaf.kind() {
        SyntaxKind::Ident => (ctx.leaf.prev_leaf(), ctx.leaf.offset()),
        kind if kind.is_trivia() => (ctx.leaf.prev_leaf(), ctx.cursor),
        _ => (Some(ctx.leaf.clone()), ctx.cursor),
    };
    let Some(introducer) = introducer else { return false };
    let starts_type = match introducer.kind() {
        SyntaxKind::Colon => introducer.parent_kind() == Some(SyntaxKind::TypeHint),
        SyntaxKind::ThinArrow | SyntaxKind::Is => true,
        SyntaxKind::Pipe => introducer.parent_kind() == Some(SyntaxKind::Binary),
        _ => false,
    };
    if !starts_type {
        return false;
    }

    ctx.from = from;
    ctx.scope_completions(false, |value| match value {
        Value::Type(_) => true,
        Value::Func(func) => func.to_element().is_some(),
        Value::Dyn(dynamic) => dynamic.is::<Pattern>(),
        _ => false,
    });
    ctx.snippet_completion("none", "none", "Nothing.");
    ctx.snippet_completion("auto", "auto", "A value that indicates a smart default.");
    true
}

/// Complete field accesses.
fn complete_field_accesses(ctx: &mut CompletionContext) -> bool {
    let (after_dot, textual_dot) = match ctx.leaf.kind() {
        SyntaxKind::Dot | SyntaxKind::QuestionDot => (true, false),
        SyntaxKind::Text | SyntaxKind::MathSymbol
            if matches!(ctx.leaf.leaf_text().as_str(), "." | "?.") =>
        {
            (true, true)
        }
        _ => (false, false),
    };

    // A field accessor in the arguments of a method on a collection:
    // "people.map(.|)", "people.sorted(key: .na|)", "people.map(.name.|)".
    // Once matched, we never fall through: generic completions are wrong here
    // (globals, fields of functions) even if the target cannot be traced.
    if let Some((accessor_start, path, call_target)) = accessor_context(ctx) {
        accessor_field_completions(ctx, &path, &call_target);
        ctx.from = accessor_start;
        return true;
    }

    // After an expression plus a dot: "emoji.|".
    if after_dot
        && let Some(prev) = ctx.leaf.prev_sibling()
        // We don't complete when we had trivia between the previous node
        // and a textual dot: `[#x .|]` or `$arrow .|$`
        && (!textual_dot || prev.range().end == ctx.leaf.range().start)
        && prev.is::<ast::Expr>() // The dot must comes after an expression.
        // And that expression must allow field access
        && (prev.parent_kind() != Some(SyntaxKind::Markup)
            || prev.prev_sibling_kind() == Some(SyntaxKind::Hash))
        && target_field_completions(ctx, &prev)
    {
        ctx.from = ctx.cursor;
        return true;
    }

    // After a path in a `match` arm that is still missing its last name:
    // "level.|". The arm ends before the dot, which is an error.
    if ctx.leaf.kind() == SyntaxKind::Error
        && ctx.leaf.leaf_text() == "."
        && let Some(arm) = ctx.leaf.prev_sibling()
        && arm.kind() == SyntaxKind::MatchArm
        && arm
            .parent()
            .and_then(|m| m.cast::<ast::MatchExpr>())
            .is_some_and(|m| m.scrutinee().is_some())
        && let Some(pattern) = arm.children().rev().find(|c| c.is::<ast::Expr>())
        && pattern.range().end == ctx.leaf.range().start
        && match_path_completions(ctx, &pattern)
    {
        ctx.from = ctx.cursor;
        return true;
    }

    // After a started field access: "emoji.fa|".
    if matches!(ctx.leaf.kind(), SyntaxKind::Ident | SyntaxKind::MathIdent)
        && let Some(prev) = ctx.leaf.prev_sibling()
        && matches!(prev.kind(), SyntaxKind::Dot | SyntaxKind::QuestionDot)
        && let Some(prev_prev) = prev.prev_sibling()
        && prev_prev.is::<ast::Expr>()
        && if is_arm_pattern(ctx.leaf.parent()) {
            match_path_completions(ctx, &prev_prev)
        } else {
            target_field_completions(ctx, &prev_prev)
        }
    {
        debug_assert!(matches!(
            ctx.leaf.parent_kind(),
            Some(SyntaxKind::FieldAccess | SyntaxKind::MathFieldAccess),
        ));
        ctx.from = ctx.leaf.offset();
        return true;
    }

    false
}

/// The segments of an accessor that precede the cursor: the field name and
/// whether it is called.
type AccessorPath = Vec<AccessorSegment>;

/// One segment of an accessor path.
struct AccessorSegment {
    name: EcoString,
    /// `None` for a field, `Some` for a call, with its arguments if they are
    /// all literals.
    call: Option<Option<LiteralArgs>>,
}

/// Argument values with their names, if named.
type LiteralArgs = Vec<(Option<Str>, Value)>;

/// The values of call arguments if all of them are literals.
fn literal_args(args: ast::Args) -> Option<LiteralArgs> {
    args.items()
        .map(|arg| match arg {
            ast::Arg::Pos(expr) => Some((None, literal_value(expr)?)),
            ast::Arg::Named(named) => Some((
                Some(named.name().get().as_str().into()),
                literal_value(named.expr())?,
            )),
            ast::Arg::Spread(_) => None,
        })
        .collect()
}

/// If the cursor is at a name of a field accessor (or at a lone dot that starts
/// or continues one) inside the arguments of a method call, returns where the
/// name starts, the segments of the accessor before it and the value the method
/// is called on.
fn accessor_context<'a>(
    ctx: &CompletionContext<'a>,
) -> Option<(usize, AccessorPath, LinkedNode<'a>)> {
    let leaf = &ctx.leaf;
    let mut path = AccessorPath::new();
    let (start, inner) = match leaf.kind() {
        // "map(.|)": the dot alone is not an accessor yet, but an error.
        SyntaxKind::Error if leaf.leaf_text() == "." => {
            (ctx.cursor, LinkedNode::clone(leaf))
        }
        // "sorted(key: .|)": after a colon it parses as a field access
        // without a target.
        SyntaxKind::Dot
            if leaf.parent_kind() == Some(SyntaxKind::FieldAccess)
                && leaf.prev_sibling().is_none() =>
        {
            (ctx.cursor, leaf.parent()?.clone())
        }
        // "map(.name.|)": a complete accessor followed by a dot is a field
        // access on it.
        SyntaxKind::Dot | SyntaxKind::QuestionDot
            if leaf.parent_kind() == Some(SyntaxKind::FieldAccess)
                && leaf.prev_sibling_kind() == Some(SyntaxKind::Accessor) =>
        {
            let accessor = leaf.prev_sibling()?;
            path = accessor_path(accessor.cast()?, None)?;
            (ctx.cursor, leaf.parent()?.clone())
        }
        // "map(.na|)", "map(.name.na|)": a name of an accessor.
        SyntaxKind::Ident
            if leaf.parent_kind() == Some(SyntaxKind::Accessor)
                && matches!(
                    leaf.prev_sibling_kind(),
                    Some(SyntaxKind::Dot | SyntaxKind::QuestionDot)
                ) =>
        {
            let accessor = leaf.parent()?;
            path = accessor_path(accessor.cast()?, Some(leaf.span()))?;
            (leaf.offset(), accessor.clone())
        }
        _ => return None,
    };
    let mut args = inner.parent()?.clone();
    if args.kind() == SyntaxKind::Named {
        args = args.parent()?.clone();
    }
    if args.kind() != SyntaxKind::Args {
        return None;
    }
    let call = args.parent()?;
    let call_ast = call.cast::<ast::FuncCall>()?;
    let ast::Expr::FieldAccess(access) = call_ast.callee() else { return None };
    let target = call.find(access.target().span())?;
    Some((start, path, target))
}

/// The segments of an accessor up to (excluding) the one at `stop`, or all of
/// them.
fn accessor_path(accessor: ast::Accessor, stop: Option<Span>) -> Option<AccessorPath> {
    let mut path = AccessorPath::new();
    for (field, _, args) in accessor.segments() {
        if stop == Some(field.span()) {
            break;
        }
        path.push(AccessorSegment {
            name: field.get().clone(),
            call: args.map(literal_args),
        });
    }
    Some(path)
}

/// Completes the fields and methods of the values reached by following `path`
/// from the elements of the collection `target` evaluates to: the names an
/// accessor like `.name` can use on each of them.
fn accessor_field_completions(
    ctx: &mut CompletionContext,
    path: &AccessorPath,
    target: &LinkedNode,
) -> bool {
    let Some((value, styles)) = analyze_expr(ctx.world, target).into_iter().next() else {
        return false;
    };
    let items: Vec<Value> = match value {
        Value::Array(array) => array.into_iter().collect(),
        Value::Dict(dict) => dict.into_iter().map(|(_, v)| v).collect(),
        _ => return false,
    };

    let start = ctx.completions.len();
    'items: for item in items {
        // A call on a known value is evaluated if its arguments are literals,
        // else only the types of the result are known, from the signature.
        let mut reached = Ok(item);
        for AccessorSegment { name, call } in path {
            reached = match (reached, call) {
                (Ok(value), None) => match value.field(name, ctx.binding_guard()) {
                    Ok(next) => Ok(next),
                    Err(_) => continue 'items,
                },
                (Ok(value), Some(args)) => match args
                    .as_ref()
                    .and_then(|args| call_method(ctx, &value, name, args))
                {
                    Some(next) => Ok(next),
                    // shortcut: only literal arguments are evaluated; trace them if needed.
                    None => Err(method_return_types(ctx, &value.ty(), name)),
                },
                (Err(types), Some(_)) => Err(types
                    .iter()
                    .flat_map(|ty| method_return_types(ctx, ty, name))
                    .collect()),
                // shortcut: a field after a call needs the value, which we do
                // not evaluate; evaluate the calls if that is needed.
                (Err(_), None) => continue 'items,
            };
        }
        match reached {
            Ok(value) => field_access_completions(ctx, &value, &styles),
            Err(types) => {
                for ty in types {
                    method_completions(ctx, ty.scope());
                }
            }
        }
    }

    // Every element lists its names: keep the first of each.
    let added = ctx.completions.split_off(start);
    let mut seen = FxHashSet::default();
    ctx.completions
        .extend(added.into_iter().filter(|c| seen.insert(c.label.clone())));
    ctx.completions.len() > start
}

/// Calls the non-mutating method `name` on `value`, if it exists and succeeds.
fn call_method(
    ctx: &CompletionContext,
    value: &Value,
    name: &str,
    args: &[(Option<Str>, Value)],
) -> Option<Value> {
    if is_mutating_method(name) {
        return None;
    }
    // The same lookup order as the evaluator's `eval_field_callee`.
    let ty = value.ty();
    let content_ty = Type::of::<Content>();
    let binding = ty.scope().get(name).or_else(|| match value {
        Value::Content(content) => content
            .elem()
            .scope()
            .get(name)
            .or_else(|| content_ty.scope().get(name)),
        _ => None,
    })?;
    let func = binding.read(ctx.binding_guard()).ok()?.clone().cast::<Func>().ok()?;
    let span = Span::detached();
    let mut call_args = Args::new(span, [value.clone()]);
    for (arg_name, arg) in args {
        match arg_name {
            None => call_args.push(span, arg.clone()),
            Some(n) => call_args.items.push(Arg {
                span,
                name: Some(n.clone()),
                value: Spanned::new(arg.clone(), span),
            }),
        }
    }
    with_engine(ctx.world, |engine| {
        func.call::<Value>(engine, Context::none().track(), call_args, span)
            .ok()
    })
}

/// The types the method `name` of type `ty` can return.
fn method_return_types(ctx: &CompletionContext, ty: &Type, name: &str) -> Vec<Type> {
    let mut types = Vec::new();
    if let Some(binding) = ty.scope().get(name)
        && let Ok(value) = binding.read(ctx.binding_guard())
        && let Ok(func) = value.clone().cast::<Func>()
        && let Some(info) = func.returns()
    {
        return_types(info, &mut types);
    }
    types
}

/// Collects the types a cast info accepts.
fn return_types(info: &CastInfo, out: &mut Vec<Type>) {
    match info {
        CastInfo::Type(ty) => out.push(ty.clone()),
        CastInfo::Union(infos) => infos.iter().for_each(|i| return_types(i, out)),
        _ => {}
    }
}

/// Whether `node` is the pattern of a `match` arm.
fn is_arm_pattern(node: Option<&LinkedNode>) -> bool {
    node.is_some_and(|node| {
        node.parent()
            .filter(|arm| {
                arm.parent()
                    .and_then(|m| m.cast::<ast::MatchExpr>())
                    .is_some_and(|m| m.scrutinee().is_some())
            })
            .and_then(|arm| arm.cast::<ast::MatchArm>())
            .is_some_and(|arm| arm.pattern().to_untyped().span() == node.span())
    })
}

/// Add completions for the names after a path in a `match` pattern, like
/// the variants after `level.`. A bare name in a pattern binds, so its traced
/// value is the matched value, while the path names a declaration.
fn match_path_completions(ctx: &mut CompletionContext, target: &LinkedNode) -> bool {
    if let Some(def) = definition(ctx.world, target)
        && let Some(def) = def.cast::<ast::EnumDef>()
    {
        for variant in def.variants().children() {
            ctx.completions.push(Completion {
                kind: CompletionKind::Constant,
                label: variant.name().get().clone(),
                apply: None,
                detail: None,
            });
        }
        return true;
    }
    match analyze_static(ctx.world, target) {
        Some(value) => {
            field_access_completions(ctx, &value, &None);
            true
        }
        None => false,
    }
}

/// Add completions for the fields of the expression before a dot, from its
/// traced value, else from the `type` declarations it is an instance of by syntax, else
/// from an import or the standard library. The last two give results in dead
/// code. Returns whether any of them applied.
fn target_field_completions(ctx: &mut CompletionContext, target: &LinkedNode) -> bool {
    if let Some((value, styles)) = analyze_expr(ctx.world, target).into_iter().next() {
        field_access_completions(ctx, &value, &styles);
        return true;
    }

    let defs = analyze_instance_types(ctx.world, target);
    if !defs.is_empty() {
        // An instance of one of several types has the members of any of them.
        let start = ctx.completions.len();
        for def in defs {
            type_def_instance_completions(ctx, def);
        }
        let added = ctx.completions.split_off(start);
        let mut seen = FxHashSet::default();
        ctx.completions
            .extend(added.into_iter().filter(|c| seen.insert(c.label.clone())));
        return true;
    }

    let types = analyze_hint_types(ctx.world, target);
    if !types.is_empty() {
        let start = ctx.completions.len();
        for ty in types {
            method_completions(ctx, ty.scope());
        }
        let added = ctx.completions.split_off(start);
        let mut seen = FxHashSet::default();
        ctx.completions
            .extend(added.into_iter().filter(|c| seen.insert(c.label.clone())));
        return true;
    }

    if is_caught_error(ctx.world, target) {
        method_completions(ctx, Type::of::<Dict>().scope());
        for (field, ty) in [("message", "str"), ("hints", "array"), ("errors", "array")] {
            ctx.completions.push(Completion {
                kind: CompletionKind::Constant,
                label: field.into(),
                apply: None,
                detail: Some(ty.into()),
            });
        }
        return true;
    }

    if let Some(value) = analyze_expr_with_fallback(ctx.world, target) {
        field_access_completions(ctx, &value, &None);
        return true;
    }

    false
}

/// Add completions for an instance of a type declared with `type` or a
/// variant of an enum declared with `enum`, read from the syntax of the
/// definition at `span`: the functions in its body and its fields, plus the
/// methods of content for a type.
fn type_def_instance_completions(ctx: &mut CompletionContext, span: Span) {
    let Some(source) = span.id().and_then(|id| ctx.world.source(id).ok()) else {
        return;
    };
    let Some(def) = LinkedNode::new(source.root()).find(span) else { return };
    let owner = owning_definition(&def);

    let body = definition_body(owner.get());
    let bindings = body.into_iter().flat_map(|body| body.body().exprs());
    let bindings = bindings.filter_map(|expr| match expr {
        ast::Expr::LetBinding(binding) => Some(binding),
        _ => None,
    });
    for binding in bindings {
        let Some(ast::Expr::Closure(closure)) = binding.init() else { continue };
        let [name] = binding.kind().bindings()[..] else { continue };
        let detail = owner
            .find(binding.span())
            .and_then(|node| find_binding_docs(&node))
            .map(|docs| docs.summary());
        let takes_args = closure.params().children().nth(1).is_some();
        ctx.custom_method_completion(name.get().clone(), takes_args, detail);
    }

    // The fields of a type or a variant with fields, or of any variant of an
    // enum. A variant without fields has its name as its only field.
    let fields: Vec<_> = if let Some(def) = def.cast::<ast::TypeDef>() {
        vec![def.params()]
    } else if let Some(variant) = def.cast::<ast::EnumVariant>() {
        variant.params().into_iter().collect()
    } else if let Some(def) = def.cast::<ast::EnumDef>() {
        if def.variants().children().any(|v| v.params().is_none()) {
            ctx.completions.push(Completion {
                kind: CompletionKind::Constant,
                label: "name".into(),
                apply: None,
                detail: Some("str".into()),
            });
        }
        def.variants().children().filter_map(|v| v.params()).collect()
    } else {
        vec![]
    };

    // Instances with fields are content.
    if !fields.is_empty() {
        method_completions(ctx, Type::of::<Content>().scope());
    }

    for param in fields.iter().flat_map(|params| params.children()) {
        let [name] = match param {
            ast::Param::Pos(pattern) => pattern.bindings(),
            ast::Param::Named(named) => vec![named.name()],
            ast::Param::Spread(_) => continue,
        }[..] else {
            continue;
        };
        ctx.completions.push(Completion {
            kind: CompletionKind::Constant,
            label: name.get().clone(),
            apply: None,
            detail: param.hint().map(|hint| hint.to_untyped().full_text()),
        });
    }
}

/// Add completions for the functions in a scope that take a `self` parameter.
fn method_completions(ctx: &mut CompletionContext, scope: &Scope) {
    for (name, binding) in scope.iter() {
        if let Ok(value) = binding.read(ctx.binding_guard())
            && let Ok(func) = value.clone().cast::<Func>()
            && let Some(param) = func.params().next()
            && param.name() == Some("self")
        {
            ctx.call_completion(name.clone(), value);
        }
    }
}

/// Add completions for all fields on a value.
fn field_access_completions(
    ctx: &mut CompletionContext,
    value: &Value,
    styles: &Option<Styles>,
) {
    let value_ty = value.ty();
    let content_ty = Type::of::<Content>();
    let custom = matches!(value, Value::Content(content) if content.is::<CustomElem>());
    // Records also have no native methods.
    let variant = matches!(value, Value::Variant(_) | Value::Record(_));
    let scopes = {
        // Instances of custom types have the methods of content and enum
        // variants have no native methods. The functions in their type's scope
        // are completed below.
        let ty = if custom {
            Some(content_ty.scope())
        } else if variant {
            None
        } else {
            Some(value_ty.scope())
        };
        let elem = match value {
            Value::Content(content) if !custom => Some(content.elem().scope()),
            _ => None,
        };
        elem.into_iter().chain(ty)
    };

    // Every function in the scope of a custom type or an enum can be called as
    // a method.
    if custom || variant {
        for (name, binding) in value_ty.scope().iter() {
            if let Ok(value) = binding.read(ctx.binding_guard())
                && let Value::Func(func) = value
            {
                let detail = find_value_docs(ctx.world, value).map(|docs| docs.summary());
                let takes_args = func.params().nth(1).is_some();
                ctx.custom_method_completion(name.clone(), takes_args, detail);
            }
        }
    }

    // Autocomplete methods from the element's or type's scope. We only complete
    // those which have a `self` parameter.
    for scope in scopes {
        method_completions(ctx, scope);
    }

    if let Some(scope) = value.scope() {
        for (name, binding) in scope.iter() {
            if !binding.is_private()
                && let Ok(value) = binding.read(ctx.binding_guard())
            {
                ctx.call_completion(name.clone(), value);
            }
        }
    }

    for &field in fields_on(&value.ty()) {
        // Complete the field name along with its value. Notes:
        // 1. No parentheses since function fields cannot currently be called
        // with method syntax;
        // 2. We can unwrap the field's value since it's a field belonging to
        // this value's type, so accessing it should not fail.
        if let Ok(value) = value.field(field, ctx.binding_guard()) {
            ctx.value_completion(field, &value);
        }
    }

    match value {
        Value::Variant(variant) => {
            if let Ok(name) = variant.field("name") {
                ctx.value_completion("name", &name);
            }
        }
        Value::Record(record) => {
            for (field, value) in record.ty.fields().iter().zip(&record.values) {
                ctx.value_completion(field.name.clone(), value);
            }
        }
        Value::Symbol(symbol) => {
            for modifier in symbol.modifiers() {
                if let Ok(modified) = symbol.clone().modified((), modifier) {
                    ctx.completions.push(Completion {
                        kind: CompletionKind::Symbol(modified.get().into()),
                        label: modifier.into(),
                        apply: None,
                        detail: None,
                    });
                }
            }
        }
        Value::Content(content) => {
            for (name, value) in content.fields() {
                ctx.value_completion(name, &value);
            }
            // A field of a custom type that has its default is not stored.
            if let Some(custom) = value_ty.to_custom() {
                for field in custom.fields() {
                    if !ctx.completions.iter().any(|c| c.label == field.name)
                        && let Some(default) = &field.default
                    {
                        ctx.value_completion(field.name.clone(), default);
                    }
                }
            }
        }
        Value::Dict(dict) => {
            for (name, value) in dict {
                ctx.value_completion(name.clone(), value);
            }
        }
        Value::Args(args) => {
            for (name, value) in &args.to_named() {
                ctx.value_completion(name.clone(), value);
            }
        }
        Value::Func(func) => {
            // Autocomplete get rules.
            if let Some((elem, styles)) = func.to_element().zip(styles.as_ref()) {
                for param in elem.params() {
                    if let Some(field_accessor) = elem.settable_field_accessor(param.name)
                    {
                        let value = field_accessor(StyleChain::new(styles));
                        ctx.value_completion(param.name, &value);
                    }
                }
            }
        }
        Value::Type(ty) => {
            // Autocomplete get rules on custom types.
            if let Some((custom, styles)) = ty.to_custom().zip(styles.as_ref()) {
                for field in custom.fields() {
                    if let Some(index) = custom.settable_index(&field.name) {
                        let value = custom.resolve(index, StyleChain::new(styles));
                        ctx.value_completion(field.name.clone(), &value);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Complete half-finished labels.
fn complete_open_labels(ctx: &mut CompletionContext) -> bool {
    // A label anywhere in code: "(<la|".
    if ctx.leaf.kind().is_error() && ctx.leaf.leaf_text().starts_with('<') {
        ctx.from = ctx.leaf.offset() + 1;
        ctx.label_completions();
        return true;
    }

    false
}

/// Complete imports.
fn complete_imports(ctx: &mut CompletionContext) -> bool {
    // In an import path for a file or package:
    // "#import "|",
    if let Some(SyntaxKind::ModuleImport | SyntaxKind::ModuleInclude) =
        ctx.leaf.parent_kind()
        && let Some(ast::Expr::Str(str)) = ctx.leaf.cast()
    {
        let value = str.get();
        ctx.from = ctx.leaf.offset();
        if value.starts_with('@') {
            let all_versions = value.contains(':');
            ctx.package_completions(all_versions);
        } else {
            ctx.file_completions_with_extensions(&["typ"]);
        }
        return true;
    }

    // Behind an import list:
    // "#import "path.typ": |",
    // "#import "path.typ": a, b, |".
    if let Some(prev) = ctx.leaf.prev_sibling()
        && let Some(ast::Expr::ModuleImport(import)) = prev.get().cast()
        && let Some(ast::Imports::Items(items)) = import.imports()
        && let Some(source) = prev.children().find(|child| child.is::<ast::Expr>())
    {
        ctx.from = ctx.cursor;
        import_item_completions(ctx, items, &source);
        return true;
    }

    // Behind a half-started identifier in an import list:
    // "#import "path.typ": thi|",
    if ctx.leaf.kind() == SyntaxKind::Ident
        && let Some(parent) = ctx.leaf.parent()
        && parent.kind() == SyntaxKind::ImportItemPath
        && let Some(grand) = parent.parent()
        && grand.kind() == SyntaxKind::ImportItems
        && let Some(great) = grand.parent()
        && let Some(ast::Expr::ModuleImport(import)) = great.get().cast()
        && let Some(ast::Imports::Items(items)) = import.imports()
        && let Some(source) = great.children().find(|child| child.is::<ast::Expr>())
    {
        ctx.from = ctx.leaf.offset();
        import_item_completions(ctx, items, &source);
        return true;
    }

    false
}

/// Add completions for all exports of a module.
fn import_item_completions<'a>(
    ctx: &mut CompletionContext<'a>,
    existing: ast::ImportItems<'a>,
    source: &LinkedNode,
) {
    let Some(value) = analyze_import(ctx.world, source) else { return };
    let Some(scope) = value.scope() else { return };

    if existing.iter().next().is_none() {
        ctx.snippet_completion("*", "*", "Import everything.");
    }

    for (name, binding) in scope.iter() {
        if !binding.is_private()
            && existing.iter().all(|item| item.original_name().as_str() != name)
            && let Ok(value) = binding.read(ctx.binding_guard())
        {
            ctx.value_completion(name.clone(), value);
        }
    }
}

/// Complete set, show, revoke, and unset rules.
fn complete_rules(ctx: &mut CompletionContext) -> bool {
    // The target of an unset rule: "unset te|".
    if ctx.leaf.kind() == SyntaxKind::Ident
        && let Some(parent) = ctx.leaf.parent()
        && let Some(unset) = parent.cast::<ast::UnsetRule>()
        && unset.target().span() == ctx.leaf.span()
    {
        ctx.from = ctx.leaf.offset();
        unset_rule_completions(ctx);
        return true;
    }

    // We don't want to complete directly behind the keyword.
    if !ctx.leaf.kind().is_trivia() {
        return false;
    }

    let Some(prev) = ctx.leaf.prev_leaf() else { return false };

    // Behind the revoke keyword: "revoke |".
    if matches!(prev.kind(), SyntaxKind::Revoke) {
        ctx.from = ctx.cursor;
        element_completions(ctx);
        return true;
    }

    // Behind the identifier `unset`: "unset |". Without a target, `unset` is
    // still an identifier.
    if is_unset_start(&prev) {
        ctx.from = ctx.cursor;
        unset_rule_completions(ctx);
        return true;
    }

    // Behind the set keyword: "set |".
    if matches!(prev.kind(), SyntaxKind::Set) {
        ctx.from = ctx.cursor;
        set_rule_completions(ctx);
        return true;
    }

    // Behind the show keyword: "show |".
    if matches!(prev.kind(), SyntaxKind::Show) {
        ctx.from = ctx.cursor;
        show_rule_selector_completions(ctx);
        return true;
    }

    // Behind a half-completed show rule: "show strong: |".
    if let Some(prev) = ctx.leaf.prev_leaf()
        && matches!(prev.kind(), SyntaxKind::Colon)
        && matches!(prev.parent_kind(), Some(SyntaxKind::ShowRule))
    {
        ctx.from = ctx.cursor;
        show_rule_recipe_completions(ctx);
        return true;
    }

    false
}

/// Whether the leaf is an identifier `unset` that can start an unset rule.
fn is_unset_start(leaf: &LinkedNode) -> bool {
    leaf.kind() == SyntaxKind::Ident
        && leaf.leaf_text() == "unset"
        && matches!(
            leaf.parent_kind(),
            Some(
                SyntaxKind::Markup
                    | SyntaxKind::Math
                    | SyntaxKind::Code
                    | SyntaxKind::ShowRule
            )
        )
}

/// Add completions for the element functions in scope.
fn element_completions(ctx: &mut CompletionContext) {
    ctx.scope_completions(
        false,
        |value| matches!(value, Value::Func(func) if func.to_element().is_some()),
    );
}

/// Add completions for the element functions and custom types in scope.
fn unset_rule_completions(ctx: &mut CompletionContext) {
    ctx.scope_completions(false, |value| match value {
        Value::Func(func) => func.to_element().is_some() || func.to_custom().is_some(),
        Value::Type(ty) => ty.to_custom().is_some(),
        _ => false,
    });
}

/// Add completions for all functions from the global scope.
fn set_rule_completions(ctx: &mut CompletionContext) {
    ctx.scope_completions(true, |value| {
        matches!(
            value,
            Value::Func(func) if func.params().any(|param| settable(func, &param))
        )
    });
}

/// Whether a parameter of a function can be set with a set rule. The named
/// fields of a custom type are settable.
fn settable(func: &Func, param: &ParamInfo) -> bool {
    param.settable() || (func.to_custom().is_some() && param.default().is_some())
}

/// Add completions for selectors.
fn show_rule_selector_completions(ctx: &mut CompletionContext) {
    ctx.scope_completions(
        false,
        |value| matches!(value, Value::Func(func) if func.to_element().is_some()),
    );

    ctx.enrich("", ": ");

    ctx.snippet_completion(
        "text selector",
        "\"${text}\": ${}",
        "Replace occurrences of specific text.",
    );

    ctx.snippet_completion(
        "regex selector",
        "regex(\"${regex}\"): ${}",
        "Replace matches of a regular expression.",
    );
}

/// Add completions for recipes.
fn show_rule_recipe_completions(ctx: &mut CompletionContext) {
    ctx.snippet_completion(
        "replacement",
        "[${content}]",
        "Replace the selected element with content.",
    );

    ctx.snippet_completion(
        "replacement (string)",
        "\"${text}\"",
        "Replace the selected element with a string of text.",
    );

    ctx.snippet_completion(
        "transformation",
        "element => [${content}]",
        "Transform the element with a function.",
    );

    ctx.scope_completions(false, |value| matches!(value, Value::Func(_)));
}

/// Complete call and set rule parameters.
///
/// FUTURE: Make this work for math functions. This will require a much deeper
/// refactoring of `param_completions` below, including handling 2d arguments
/// correctly and ensuring we add a hash in math when suggesting to insert
/// values that aren't strings.
fn complete_params(ctx: &mut CompletionContext) -> bool {
    // Ensure that we are in a function call or set rule's argument list.
    let (callee, set, unset, args, args_linked) = if let Some(parent) = ctx.leaf.parent()
        && let Some(parent) = match parent.kind() {
            SyntaxKind::Named => parent.parent(),
            _ => Some(parent),
        }
        && let Some(args) = parent.get().cast::<ast::Args>()
        && let Some(grand) = parent.parent()
        && let Some(expr) = grand.get().cast::<ast::Expr>()
        && let set = matches!(expr, ast::Expr::SetRule(_))
        && let unset = matches!(expr, ast::Expr::UnsetRule(_))
        && let Some(callee) = match expr {
            ast::Expr::FuncCall(call) => Some(call.callee()),
            ast::Expr::SetRule(set) => Some(set.target()),
            ast::Expr::UnsetRule(unset) => Some(unset.target()),
            _ => None,
        }
        && let Some(callee) = grand.find(callee.span())
    {
        (callee, set, unset, args, parent)
    } else {
        return false;
    };

    // Find the piece of syntax that decides what we're completing.
    let mut deciding = ctx.leaf.clone();
    while !matches!(
        deciding.kind(),
        SyntaxKind::LeftParen
            | SyntaxKind::RightParen
            | SyntaxKind::Comma
            | SyntaxKind::Colon
    ) {
        let Some(prev) = deciding.prev_leaf() else { break };
        deciding = prev;
    }

    // Fields of an unset rule: "unset text(|)", "unset text(fill, |)".
    if unset {
        if let SyntaxKind::LeftParen | SyntaxKind::Comma = deciding.kind() {
            if let Some(next) = deciding.next_leaf() {
                ctx.from = ctx.cursor.min(next.offset());
            }
            unset_field_completions(ctx, &callee, args);
        }
        return true;
    }

    // Parameter values: "func(param:|)", "func(param: |)".
    if let SyntaxKind::Colon = deciding.kind()
        && let Some(prev) = deciding.prev_leaf()
        && let Some(param) = prev.get().cast::<ast::Ident>()
    {
        if let Some(next) = deciding.next_leaf() {
            ctx.from = ctx.cursor.min(next.offset());
        }

        named_param_value_completions(ctx, &callee, &param);
        return true;
    }

    // Parameters: "func(|)", "func(hi|)", "func(12, |)", "func(12,|)" [explicit mode only]
    if let SyntaxKind::LeftParen | SyntaxKind::Comma = deciding.kind()
        && (deciding.kind() != SyntaxKind::Comma
            || deciding.range().end < ctx.cursor
            || ctx.explicit)
    {
        if let Some(next) = deciding.next_leaf() {
            ctx.from = ctx.cursor.min(next.offset());
        }

        param_completions(ctx, &callee, set, args, args_linked);
        return true;
    }

    false
}

/// Add completions for the fields an unset rule can unset: the settable fields
/// of the element or custom type that are not listed yet.
fn unset_field_completions<'a>(
    ctx: &mut CompletionContext<'a>,
    callee: &LinkedNode<'a>,
    args: ast::Args<'a>,
) {
    let Some(value) = analyze_expr_with_fallback(ctx.world, callee) else { return };
    let Ok(func) = value.cast::<Func>() else { return };
    // Shorthands like `spacing` of `block` are settable, but have no field.
    let has_field = |name: &str| match func.to_element() {
        Some(elem) => elem.field_id(name).is_some(),
        None => func.to_custom().is_some(),
    };

    let existing: FxHashSet<_> = args
        .items()
        .filter_map(|arg| match arg {
            ast::Arg::Pos(ast::Expr::Ident(ident)) => Some(ident.get().clone()),
            _ => None,
        })
        .collect();

    for param in func.params() {
        let Some(name) = param.name() else { continue };
        if !settable(&func, &param) || !has_field(name) || existing.contains(name) {
            continue;
        }

        ctx.completions.push(Completion {
            kind: CompletionKind::Param,
            label: name.into(),
            apply: None,
            detail: find_param_docs(ctx.world, &param).map(|docs| docs.summary()),
        });
    }

    if ctx.before.ends_with(',') {
        ctx.enrich(" ", "");
    }
}

/// Add completions for the parameters of a function.
fn param_completions<'a>(
    ctx: &mut CompletionContext<'a>,
    callee: &LinkedNode<'a>,
    set: bool,
    args: ast::Args<'a>,
    args_linked: &LinkedNode<'a>,
) {
    let Some(signature) = Signature::of_callee(ctx.world, callee) else { return };

    // Determine which arguments are already present.
    let mut existing_positional = 0;
    let mut existing_named = FxHashSet::default();
    for arg in args.items() {
        match arg {
            ast::Arg::Pos(_) => {
                let Some(node) = args_linked.find(arg.span()) else { continue };
                if node.range().end < ctx.cursor {
                    existing_positional += 1;
                }
            }
            ast::Arg::Named(named) => {
                existing_named.insert(named.name().as_str());
            }
            ast::Arg::Spread(_) => {}
        }
    }

    let mut skipped_positional = 0;
    for param in &signature.params {
        if set && !param.settable {
            continue;
        }

        // A positional parameter that is already passed by name takes no
        // positional argument.
        let passed_by_name = param.named
            && param
                .name
                .as_deref()
                .is_some_and(|name| existing_named.contains(name));
        if passed_by_name {
            continue;
        }

        if param.positional {
            if skipped_positional < existing_positional && !param.variadic {
                skipped_positional += 1;
                continue;
            }

            param_value_completions(ctx, &signature, param);
        }

        if let Some(name) = &param.name
            && param.named
        {
            let apply = if name == "caption" {
                eco_format!("{name}: [${{}}]")
            } else {
                eco_format!("{name}: ${{}}")
            };

            ctx.completions.push(Completion {
                kind: CompletionKind::Param,
                label: name.clone(),
                apply: Some(apply),
                detail: param.detail(),
            });
        }
    }

    if ctx.before.ends_with(',') {
        ctx.enrich(" ", "");
    }
}

/// Add completions for the values of a named function parameter.
fn named_param_value_completions(
    ctx: &mut CompletionContext,
    callee: &LinkedNode,
    name: &str,
) {
    let Some(signature) = Signature::of_callee(ctx.world, callee) else { return };
    let Some(param) = signature
        .params
        .iter()
        .find(|param| param.named && param.name.as_deref() == Some(name))
    else {
        return;
    };

    param_value_completions(ctx, &signature, param);

    if ctx.before.ends_with(':') {
        ctx.enrich(" ", "");
    }
}

/// Add completions for the values of a parameter.
fn param_value_completions(
    ctx: &mut CompletionContext,
    signature: &Signature,
    param: &SignatureParam,
) {
    let name = param.name.as_deref();
    let func_name = signature.func.as_ref().and_then(Func::name);
    if name == Some("font") {
        ctx.font_completions();
    } else if let Some(extensions) = path_completion(func_name, name) {
        ctx.file_completions_with_extensions(extensions);
    } else if func_name == Some("figure") && name == Some("body") {
        ctx.snippet_completion("image", "image(\"${}\"),", "An image in a figure.");
        ctx.snippet_completion("table", "table(\n  ${}\n),", "A table in a figure.");
    }

    match &param.info {
        Some(ParamInfo::Native(native)) => ctx.cast_completions(&native.input),
        _ => {
            let accepted = param.accepted(ctx.world);
            accepted_completions(ctx, &accepted, param.ty.as_deref());
        }
    }
}

/// Add completions for the kinds of values a type hint accepts, with the
/// declared type as their detail.
fn accepted_completions(
    ctx: &mut CompletionContext,
    accepted: &[Accepted],
    declared: Option<&str>,
) {
    let start = ctx.completions.len();
    for accepted in accepted {
        match accepted {
            Accepted::Value(value) => {
                ctx.value_completion_full(None, value, false, None, declared);
            }
            Accepted::Type(ty) if *ty == Type::of::<NoneValue>() => {
                ctx.value_completion_full(None, &Value::None, false, None, declared);
            }
            Accepted::Type(ty) if *ty == Type::of::<AutoValue>() => {
                ctx.value_completion_full(None, &Value::Auto, false, None, declared);
            }
            Accepted::Type(ty) if *ty == Type::of::<bool>() => {
                for value in [false, true] {
                    let value = Value::Bool(value);
                    ctx.value_completion_full(None, &value, false, None, declared);
                }
            }
            Accepted::Type(ty) => ctx.cast_completions(&CastInfo::Type(ty.clone())),
            Accepted::Variant(path) => ctx.completions.push(Completion {
                kind: CompletionKind::Constant,
                label: path.clone(),
                apply: None,
                detail: declared.map(Into::into),
            }),
            Accepted::Constructor(name) => ctx.completions.push(Completion {
                kind: CompletionKind::Func,
                label: name.clone(),
                apply: Some(eco_format!("{name}(${{}})")),
                detail: declared.map(Into::into),
            }),
        }
    }

    // A union may name the same value twice, like `none` in `(int | none)?`.
    let added = ctx.completions.split_off(start);
    let mut seen = FxHashSet::default();
    ctx.completions
        .extend(added.into_iter().filter(|c| seen.insert(c.label.clone())));
}

/// Returns which file extensions to complete for the given parameter if any.
fn path_completion(
    func: Option<&str>,
    param: Option<&str>,
) -> Option<&'static [&'static str]> {
    Some(match (func, param.unwrap_or_default()) {
        (Some("image"), "source") => {
            &["png", "jpg", "jpeg", "gif", "svg", "svgz", "webp", "pdf"]
        }
        (Some("csv"), "source") => &["csv"],
        (Some("plugin"), "source") => &["wasm"],
        (Some("cbor"), "source") => &["cbor"],
        (Some("json"), "source") => &["json"],
        (Some("toml"), "source") => &["toml"],
        (Some("xml"), "source") => &["xml"],
        (Some("yaml"), "source") => &["yml", "yaml"],
        (Some("bibliography"), "sources") => &["bib", "yml", "yaml"],
        (Some("bibliography"), "style") => &["csl"],
        (Some("cite"), "style") => &["csl"],
        (Some("raw"), "syntaxes") => &["sublime-syntax"],
        (Some("raw"), "theme") => &["tmtheme"],
        (_, "path") => &[],
        _ => return None,
    })
}

/// Complete in markup mode.
fn complete_markup(ctx: &mut CompletionContext) -> bool {
    debug_assert_eq!(ctx.leaf.mode_after(), Some(SyntaxMode::Markup));

    // Start of a reference: "@|".
    if ctx.leaf.kind() == SyntaxKind::Text && ctx.before.ends_with("@") {
        ctx.from = ctx.cursor;
        ctx.label_completions();
        return true;
    }

    // An existing reference: "@he|".
    if ctx.leaf.kind() == SyntaxKind::RefMarker {
        ctx.from = ctx.leaf.offset() + 1;
        ctx.label_completions();
        return true;
    }

    // Behind a half-completed binding: "#let x = |".
    if let Some(prev) = ctx.leaf.prev_leaf()
        && prev.kind() == SyntaxKind::Eq
        && prev.parent_kind() == Some(SyntaxKind::LetBinding)
    {
        ctx.from = ctx.cursor;
        code_completions(ctx, false);
        return true;
    }

    // Behind a half-completed context block: "#context |".
    if let Some(prev) = ctx.leaf.prev_leaf()
        && prev.kind() == SyntaxKind::Context
    {
        ctx.from = ctx.cursor;
        code_completions(ctx, false);
        return true;
    }

    // Directly after a raw block.
    let mut s = Scanner::new(ctx.text);
    s.jump(ctx.leaf.offset());
    if s.eat_if("```") {
        s.eat_while('`');
        let start = s.cursor();
        if s.eat_if(is_id_start) {
            s.eat_while(is_id_continue);
        }
        if s.cursor() == ctx.cursor {
            ctx.from = start;
            ctx.raw_completions();
        }
        return true;
    }

    // Anywhere: "|".
    if ctx.explicit {
        ctx.from = ctx.cursor;
        markup_completions(ctx);
        return true;
    }

    false
}

/// Add completions for markup snippets.
#[rustfmt::skip]
fn markup_completions(ctx: &mut CompletionContext) {
    ctx.snippet_completion(
        "expression",
        "#${}",
        "Variables, function calls, blocks, and more.",
    );

    ctx.snippet_completion(
        "linebreak",
        "\\\n${}",
        "Inserts a forced linebreak.",
    );

    ctx.snippet_completion(
        "strong text",
        "*${strong}*",
        "Strongly emphasizes content by increasing the font weight.",
    );

    ctx.snippet_completion(
        "emphasized text",
        "_${emphasized}_",
        "Emphasizes content by setting it in italic font style.",
    );

    ctx.snippet_completion(
        "raw text",
        "`${text}`",
        "Displays text verbatim, in monospace.",
    );

    ctx.snippet_completion(
        "code listing",
        "```${lang}\n${code}\n```",
        "Inserts computer code with syntax highlighting.",
    );

    ctx.snippet_completion(
        "hyperlink",
        "https://${example.com}",
        "Links to a URL.",
    );

    ctx.snippet_completion(
        "label",
        "<${name}>",
        "Makes the preceding element referenceable.",
    );

    ctx.snippet_completion(
        "reference",
        "@${name}",
        "Inserts a reference to a label.",
    );

    ctx.snippet_completion(
        "heading",
        "= ${title}",
        "Inserts a section heading.",
    );

    ctx.snippet_completion(
        "list item",
        "- ${item}",
        "Inserts an item of a bullet list.",
    );

    ctx.snippet_completion(
        "enumeration item",
        "+ ${item}",
        "Inserts an item of a numbered list.",
    );

    ctx.snippet_completion(
        "enumeration item (numbered)",
        "${number}. ${item}",
        "Inserts an explicitly numbered list item.",
    );

    ctx.snippet_completion(
        "term list item",
        "/ ${term}: ${description}",
        "Inserts an item of a term list.",
    );

    ctx.snippet_completion(
        "math (inline)",
        "$${x}$",
        "Inserts an inline-level mathematical equation.",
    );

    ctx.snippet_completion(
        "math (block)",
        "$ ${sum_x^2} $",
        "Inserts a block-level mathematical equation.",
    );
}

/// Complete in math mode.
fn complete_math(ctx: &mut CompletionContext) -> bool {
    debug_assert_eq!(ctx.leaf.mode_after(), Some(SyntaxMode::Math));

    // Behind existing atom or identifier: "$a|$" or "$abc|$".
    if matches!(ctx.leaf.kind(), SyntaxKind::MathLetter | SyntaxKind::MathIdent) {
        ctx.from = ctx.leaf.offset();
        math_completions(ctx);
        return true;
    }

    // Anywhere: "$|$".
    if ctx.explicit {
        ctx.from = ctx.cursor;
        math_completions(ctx);
        return true;
    }

    false
}

/// Add completions for math snippets.
#[rustfmt::skip]
fn math_completions(ctx: &mut CompletionContext) {
    ctx.scope_completions(true, |_| true);

    ctx.snippet_completion(
        "subscript",
        "${x}_${2:2}",
        "Sets something in subscript.",
    );

    ctx.snippet_completion(
        "superscript",
        "${x}^${2:2}",
        "Sets something in superscript.",
    );

    ctx.snippet_completion(
        "fraction",
        "${x}/${y}",
        "Inserts a fraction.",
    );
}

/// Complete in code mode.
fn complete_code(ctx: &mut CompletionContext) -> bool {
    debug_assert_eq!(ctx.leaf.mode_after(), Some(SyntaxMode::Code));

    // Start of embedded code in markup or math: "[#|]", "$#|$".
    // (if not in markup or math, the kind would be an `Error`).
    if ctx.leaf.kind() == SyntaxKind::Hash {
        ctx.from = ctx.cursor;
        code_completions(ctx, true);
        return true;
    }

    // An existing identifier: "{ pa| }".
    // Ignores named pair keys as they are not variables (as in "(pa|: 23)").
    if ctx.leaf.kind() == SyntaxKind::Ident
        && (ctx.leaf.index() > 0 || ctx.leaf.parent_kind() != Some(SyntaxKind::Named))
    {
        ctx.from = ctx.leaf.offset();
        code_completions(ctx, false);
        return true;
    }

    // Anywhere: "{ | }", "(|)", "(1,|)", "(a:|)".
    // But not within or after an expression, and also not part of a dictionary
    // key (as in "(pa: |,)")
    if ctx.explicit
        && ctx.leaf.parent_kind() != Some(SyntaxKind::Dict)
        && (ctx.leaf.kind().is_trivia()
            || matches!(
                ctx.leaf.kind(),
                SyntaxKind::LeftParen
                    | SyntaxKind::LeftBrace
                    | SyntaxKind::Comma
                    | SyntaxKind::Colon
            ))
    {
        ctx.from = ctx.cursor;
        code_completions(ctx, false);
        return true;
    }

    false
}

/// Add completions for expression snippets.
#[rustfmt::skip]
fn code_completions(ctx: &mut CompletionContext, hash: bool) {
    if hash {
        ctx.scope_completions(true, |value| {
            // If we are in markup, ignore colors, directions, and alignments.
            // They are useless and bloat the autocomplete results.
            let ty = value.ty();
            ty != Type::of::<Color>()
                && ty != Type::of::<Dir>()
                && ty != Type::of::<Alignment>()
        });
    } else {
        ctx.scope_completions(true, |_| true);
    }

    ctx.snippet_completion(
        "function call",
        "${function}(${arguments})[${body}]",
        "Evaluates a function.",
    );

    ctx.snippet_completion(
        "code block",
        "{ ${} }",
        "Inserts a nested code block.",
    );

    ctx.snippet_completion(
        "content block",
        "[${content}]",
        "Switches into markup mode.",
    );

    ctx.snippet_completion(
        "set rule",
        "set ${}",
        "Sets style properties on an element.",
    );

    ctx.snippet_completion(
        "show rule",
        "show ${}",
        "Redefines the look of an element.",
    );

    ctx.snippet_completion(
        "show rule (everything)",
        "show: ${}",
        "Transforms everything that follows.",
    );

    ctx.snippet_completion(
        "revoke rule",
        "revoke ${}",
        "Disables earlier show rules for an element.",
    );

    ctx.snippet_completion(
        "unset rule",
        "unset ${}",
        "Resets an element's properties to their defaults.",
    );

    ctx.snippet_completion(
        "context expression",
        "context ${}",
        "Provides contextual data.",
    );

    ctx.snippet_completion(
        "let binding",
        "let ${name} = ${value}",
        "Saves a value in a variable.",
    );

    ctx.snippet_completion(
        "let binding (function)",
        "let ${name}(${params}) = ${output}",
        "Defines a function.",
    );

    ctx.snippet_completion(
        "type declaration",
        "type ${name}(${fields}) {\n\t${}\n}",
        "Declares a type with fields and methods.",
    );

    ctx.snippet_completion(
        "enum declaration",
        "enum ${name}(${variants}) {\n\t${}\n}",
        "Declares a type with a fixed set of variants.",
    );

    ctx.snippet_completion(
        "if conditional",
        "if ${1 < 2} {\n\t${}\n}",
        "Computes or inserts something conditionally.",
    );

    ctx.snippet_completion(
        "if-else conditional",
        "if ${1 < 2} {\n\t${}\n} else {\n\t${}\n}",
        "Computes or inserts different things based on a condition.",
    );

    ctx.snippet_completion(
        "if-is conditional",
        "if ${value} is (${a}, ${b}) {\n\t${}\n} else {\n\t${}\n}",
        "Computes or inserts something if a value matches a pattern.",
    );

    ctx.snippet_completion(
        "try-catch expression",
        "try {\n\t${}\n} catch ${error} {\n\t${}\n}",
        "Computes or inserts something, with a fallback if it fails.",
    );

    ctx.snippet_completion(
        "match expression",
        "match ${value} {\n\t${pattern} => ${},\n\t_ => ${},\n}",
        "Computes or inserts something based on which pattern a value matches.",
    );

    ctx.snippet_completion(
        "while loop",
        "while ${1 < 2} {\n\t${}\n}",
        "Computes or inserts something while a condition is met.",
    );

    ctx.snippet_completion(
        "while-is loop",
        "while ${value} is (${head}, ..${rest}) {\n\t${}\n}",
        "Computes or inserts something while a value matches a pattern.",
    );

    ctx.snippet_completion(
        "for loop",
        "for ${value} in ${(1, 2, 3)} {\n\t${}\n}",
        "Computes or inserts something for each value in a collection.",
    );

    ctx.snippet_completion(
        "for loop (with key)",
        "for (${key}, ${value}) in ${(a: 1, b: 2)} {\n\t${}\n}",
        "Computes or inserts something for each key and value in a collection.",
    );

    ctx.snippet_completion(
        "break",
        "break",
        "Exits early from a loop.",
    );

    ctx.snippet_completion(
        "continue",
        "continue",
        "Continues with the next iteration of a loop.",
    );

    ctx.snippet_completion(
        "return",
        "return ${output}",
        "Returns early from a function.",
    );

    ctx.snippet_completion(
        "import (file)",
        "import \"${}\": ${}",
        "Imports variables from another file.",
    );

    ctx.snippet_completion(
        "import (package)",
        "import \"@${}\": ${}",
        "Imports variables from a package.",
    );

    ctx.snippet_completion(
        "include (file)",
        "include \"${}\"",
        "Includes content from another file.",
    );

    ctx.snippet_completion(
        "array literal",
        "(${1, 2, 3})",
        "Creates a sequence of values.",
    );

    ctx.snippet_completion(
        "dictionary literal",
        "(${a: 1, b: 2})",
        "Creates a mapping from names to value.",
    );

    if !hash {
        ctx.snippet_completion(
            "function",
            "(${params}) => ${output}",
            "Creates an unnamed function.",
        );
    }
}

/// See if the AST node is somewhere within a show rule applying to equations
fn is_in_equation_show_rule(leaf: &LinkedNode<'_>) -> bool {
    let mut node = leaf;
    while let Some(parent) = node.parent() {
        if let Some(expr) = parent.get().cast::<ast::Expr>()
            && let ast::Expr::ShowRule(show) = expr
            && let Some(ast::Expr::FieldAccess(field)) = show.selector()
            && field.field().as_str() == "equation"
        {
            return true;
        }
        node = parent;
    }
    false
}

/// Context for autocompletion.
struct CompletionContext<'a> {
    world: &'a (dyn IdeWorld + 'a),
    output: Option<&'a dyn Output>,
    text: &'a str,
    before: &'a str,
    after: &'a str,
    leaf: &'a LinkedNode<'a>,
    cursor: usize,
    explicit: bool,
    from: usize,
    completions: Vec<Completion>,
    seen_casts: FxHashSet<u128>,
}

impl<'a> CompletionContext<'a> {
    /// Create a new autocompletion context.
    fn new(
        world: &'a (dyn IdeWorld + 'a),
        output: Option<&'a dyn Output>,
        source: &'a Source,
        leaf: &'a LinkedNode<'a>,
        cursor: usize,
        explicit: bool,
    ) -> Self {
        let text = source.text();
        Self {
            world,
            output,
            text,
            before: &text[..cursor],
            after: &text[cursor..],
            leaf,
            cursor,
            explicit,
            from: cursor,
            completions: vec![],
            seen_casts: FxHashSet::default(),
        }
    }

    /// A small window of context before the cursor.
    fn before_window(&self, size: usize) -> &str {
        Scanner::new(self.before).get(self.cursor.saturating_sub(size)..self.cursor)
    }

    /// Add a prefix and suffix to all applications.
    fn enrich(&mut self, prefix: &str, suffix: &str) {
        for Completion { label, apply, .. } in &mut self.completions {
            let current = apply.as_ref().unwrap_or(label);
            *apply = Some(eco_format!("{prefix}{current}{suffix}"));
        }
    }

    /// Add a snippet completion.
    fn snippet_completion(
        &mut self,
        label: &'static str,
        snippet: &'static str,
        docs: &'static str,
    ) {
        self.completions.push(Completion {
            kind: CompletionKind::Syntax,
            label: label.into(),
            apply: Some(snippet.into()),
            detail: Some(docs.into()),
        });
    }

    /// Add completions for all font families.
    fn font_completions(&mut self) {
        let book = self.world.book();
        let equation = is_in_equation_show_rule(self.leaf);
        for (family, iter) in book.families() {
            let variants: Vec<_> = iter.filter_map(|id| book.info(id)).collect();
            let is_math = variants.iter().any(|f| f.flags.contains(FontFlags::MATH));
            let detail = summarize_font_family(variants);
            if !equation || is_math {
                self.str_completion(
                    family,
                    Some(CompletionKind::Font),
                    Some(detail.as_str()),
                );
            }
        }
    }

    /// Add completions for all available packages.
    fn package_completions(&mut self, all_versions: bool) {
        let mut packages: Vec<_> = self.world.packages().iter().collect();
        packages.sort_by_key(|(spec, _)| {
            (&spec.namespace, &spec.name, Reverse(spec.version))
        });
        if !all_versions {
            packages.dedup_by_key(|(spec, _)| (&spec.namespace, &spec.name));
        }
        for (package, description) in packages {
            self.str_completion(
                eco_format!("{package}"),
                Some(CompletionKind::Package),
                description.as_deref(),
            );
        }
    }

    /// Add completions for all available files.
    fn file_completions(&mut self, mut filter: impl FnMut(&VirtualPath) -> bool) {
        let Some(current_id) = self.leaf.span().id() else { return };
        let Some(current_dir) = current_id.vpath().parent() else { return };

        let prefix =
            Some(self.before[self.from..].trim_matches('\"')).filter(|s| !s.is_empty());

        let mut paths: Vec<EcoString> = self
            .world
            .files(current_id, prefix)
            .iter()
            .filter(|&path| path != current_id.vpath() && filter(path))
            .map(|path| path.relative_from(&current_dir))
            .collect();

        paths.sort();

        for path in paths {
            self.str_completion(path, Some(CompletionKind::Path), None);
        }
    }

    /// Add completions for all files with any of the given extensions.
    ///
    /// If the array is empty, all extensions are allowed.
    fn file_completions_with_extensions(&mut self, extensions: &[&str]) {
        if extensions.is_empty() {
            self.file_completions(|_| true);
        }
        self.file_completions(|path| {
            let ext = path
                .extension()
                .map(EcoString::from)
                .unwrap_or_default()
                .to_lowercase();
            extensions.contains(&ext.as_str())
        });
    }

    /// Add completions for raw block tags.
    fn raw_completions(&mut self) {
        for (name, mut tags) in RawElem::languages() {
            let lower = name.to_lowercase();
            if !tags.contains(&lower.as_str()) {
                tags.push(lower.as_str());
            }

            tags.retain(|tag| is_ident(tag));
            if tags.is_empty() {
                continue;
            }

            self.completions.push(Completion {
                kind: CompletionKind::Constant,
                label: name.into(),
                apply: Some(tags[0].into()),
                detail: Some(repr::separated_list(&tags, " or ").into()),
            });
        }
    }

    /// Add completions for labels and references.
    fn label_completions(&mut self) {
        let Some(output) = self.output else { return };
        let (labels, split) = analyze_labels(output);

        let head = &self.text[..self.from];
        let at = head.ends_with('@');
        let open = !at && !head.ends_with('<');
        let close = !at && !self.after.starts_with('>');
        let citation = !at && self.before_window(15).contains("cite");

        let (skip, take) = if at {
            (0, usize::MAX)
        } else if citation {
            (split, usize::MAX)
        } else {
            (0, split)
        };

        for (label, detail) in labels.into_iter().skip(skip).take(take) {
            self.completions.push(Completion {
                kind: CompletionKind::Label,
                apply: (open || close).then(|| {
                    eco_format!(
                        "{}{}{}",
                        if open { "<" } else { "" },
                        label.resolve(),
                        if close { ">" } else { "" }
                    )
                }),
                label: label.resolve().as_str().into(),
                detail,
            });
        }
    }

    /// Add a completion for an arbitrary value.
    fn value_completion(&mut self, label: impl Into<EcoString>, value: &Value) {
        self.value_completion_full(Some(label.into()), value, false, None, None);
    }

    /// Add a completion for an arbitrary value, adding parentheses if it's a function.
    fn call_completion(&mut self, label: impl Into<EcoString>, value: &Value) {
        self.value_completion_full(Some(label.into()), value, true, None, None);
    }

    /// Add a completion for a function of a custom type, called as a method.
    /// Its first parameter is the instance, so the call takes arguments only
    /// if `takes_args` says there are further parameters.
    fn custom_method_completion(
        &mut self,
        label: EcoString,
        takes_args: bool,
        detail: Option<EcoString>,
    ) {
        let apply = (!self.after.starts_with(['(', '['])).then(|| {
            if takes_args {
                eco_format!("{label}(${{}})")
            } else {
                eco_format!("{label}()${{}}")
            }
        });
        self.completions.push(Completion {
            kind: CompletionKind::Func,
            label,
            apply,
            detail,
        });
    }

    /// Add a completion for a specific string literal.
    fn str_completion(
        &mut self,
        string: impl Into<EcoString>,
        kind: Option<CompletionKind>,
        detail: Option<&str>,
    ) {
        let string = string.into();
        self.value_completion_full(None, &Value::Str(string.into()), false, kind, detail);
    }

    /// Add a completion for a specific value.
    fn value_completion_full(
        &mut self,
        label: Option<EcoString>,
        value: &Value,
        parens: bool,
        kind: Option<CompletionKind>,
        detail: Option<&str>,
    ) {
        let at = label.as_deref().is_some_and(|field| !is_ident(field));
        let label = label.unwrap_or_else(|| value.repr());

        let detail = detail.map(Into::into).or_else(|| match value {
            Value::Symbol(_) => None,
            Value::Func(_) | Value::Type(_) => match value.clone().cast::<Func>() {
                Ok(func) if func.as_closure().is_some() || func.to_custom().is_some() => {
                    Signature::of_func(self.world, func).detail()
                }
                _ => find_value_docs(self.world, value).map(|docs| docs.summary()),
            },
            v => {
                let repr = v.repr();
                (repr.as_str() != label).then_some(repr)
            }
        });

        let mut apply = None;
        if parens
            && matches!(value, Value::Func(_))
            && !self.after.starts_with(['(', '['])
        {
            if let Value::Func(func) = value {
                let bracket_mode = if self.leaf.mode_after() == Some(SyntaxMode::Math) {
                    BracketMode::RoundWithin
                } else {
                    BracketMode::of(func)
                };
                apply = Some(match bracket_mode {
                    BracketMode::RoundAfter => eco_format!("{label}()${{}}"),
                    BracketMode::RoundWithin => eco_format!("{label}(${{}})"),
                    BracketMode::RoundNewline => eco_format!("{label}(\n  ${{}}\n)"),
                    BracketMode::SquareWithin => eco_format!("{label}[${{}}]"),
                });
            }
        } else if at {
            apply = Some(eco_format!("at(\"{label}\")"));
        } else if label.starts_with('"')
            && self.after.starts_with('"')
            && let Some(trimmed) = label.strip_suffix('"')
        {
            apply = Some(trimmed.into());
        }

        self.completions.push(Completion {
            kind: kind.unwrap_or_else(|| match value {
                Value::Func(_) => CompletionKind::Func,
                Value::Type(_) => CompletionKind::Type,
                Value::Symbol(s) => CompletionKind::Symbol(s.get().into()),
                _ => CompletionKind::Constant,
            }),
            label,
            apply,
            detail,
        });
    }

    /// Add completions for a castable.
    fn cast_completions(&mut self, cast: &CastInfo) {
        // Prevent duplicate completions from appearing.
        if !self.seen_casts.insert(typst::utils::hash128(cast)) {
            return;
        }

        match cast {
            // Any value fits: offer everything in scope, as in plain code.
            CastInfo::Any => self.scope_completions(true, |_| true),
            CastInfo::Value(value, docs) => {
                self.value_completion_full(None, value, false, None, Some(docs));
            }
            CastInfo::Type(ty) => {
                if *ty == Type::of::<NoneValue>() {
                    self.snippet_completion("none", "none", "Nothing.");
                } else if *ty == Type::of::<AutoValue>() {
                    self.snippet_completion("auto", "auto", "A smart default.");
                } else if *ty == Type::of::<bool>() {
                    self.snippet_completion("false", "false", "No / Disabled.");
                    self.snippet_completion("true", "true", "Yes / Enabled.");
                } else if *ty == Type::of::<Color>() {
                    self.snippet_completion(
                        "luma()",
                        "luma(${v})",
                        "A custom grayscale color.",
                    );
                    self.snippet_completion(
                        "rgb()",
                        "rgb(${r}, ${g}, ${b}, ${a})",
                        "A custom RGBA color.",
                    );
                    self.snippet_completion(
                        "cmyk()",
                        "cmyk(${c}, ${m}, ${y}, ${k})",
                        "A custom CMYK color.",
                    );
                    self.snippet_completion(
                        "oklab()",
                        "oklab(${l}, ${a}, ${b}, ${alpha})",
                        "A custom Oklab color.",
                    );
                    self.snippet_completion(
                        "oklch()",
                        "oklch(${l}, ${chroma}, ${hue}, ${alpha})",
                        "A custom Oklch color.",
                    );
                    self.snippet_completion(
                        "color.linear-rgb()",
                        "color.linear-rgb(${r}, ${g}, ${b}, ${a})",
                        "A custom linear RGBA color.",
                    );
                    self.snippet_completion(
                        "color.hsv()",
                        "color.hsv(${h}, ${s}, ${v}, ${a})",
                        "A custom HSVA color.",
                    );
                    self.snippet_completion(
                        "color.hsl()",
                        "color.hsl(${h}, ${s}, ${l}, ${a})",
                        "A custom HSLA color.",
                    );
                    self.scope_completions(false, |value| value.ty() == *ty);
                } else if *ty == Type::of::<Label>() {
                    self.label_completions();
                } else if *ty == Type::of::<Func>() {
                    self.snippet_completion(
                        "function",
                        "(${params}) => ${output}",
                        "A custom function.",
                    );
                } else {
                    self.completions.push(Completion {
                        kind: CompletionKind::Syntax,
                        label: ty.long_name().into(),
                        apply: Some(eco_format!("${{{ty}}}")),
                        detail: Some(eco_format!("A value of type {ty}.")),
                    });
                    self.scope_completions(false, |value| value.ty() == *ty);
                }
            }
            CastInfo::Union(union) => {
                for info in union {
                    self.cast_completions(info);
                }
            }
        }
    }

    /// Add completions for definitions that are available at the cursor.
    ///
    /// Filters the global/math scope with the given filter.
    fn scope_completions(&mut self, parens: bool, filter_fn: impl Fn(&Value) -> bool) {
        // When any of the constituent parts of the value matches the filter,
        // that's ok as well. For example, when autocompleting `#rect(fill: |)`,
        // we propose colors, but also dictionaries and modules that contain
        // colors.
        let guard = self.binding_guard();
        let filter = |value: &Value| check_value_recursively(&guard, value, &filter_fn);

        let mut defined = BTreeMap::<EcoString, (Option<Value>, Span)>::new();
        named_items(self.world, self.leaf.clone(), |item| {
            let name = item.name();
            if !name.is_empty() && item.value().as_ref().is_none_or(filter) {
                defined.insert(name.clone(), (item.value(), item.span()));
            }

            None::<()>
        });

        let mut root = self.leaf.clone();
        while let Some(parent) = root.parent() {
            root = parent.clone();
        }

        for (name, (value, span)) in &defined {
            if let Some(value) = value {
                self.value_completion(name.clone(), value);
            } else if let Some(signature) = root
                .find(*span)
                .and_then(|decl| Signature::of_declaration(self.world, &decl))
            {
                // A function or type defined in this file, whose value is not
                // known without tracing.
                self.completions.push(Completion {
                    kind: CompletionKind::Func,
                    label: name.clone(),
                    apply: None,
                    detail: signature.detail(),
                });
            } else {
                self.completions.push(Completion {
                    kind: CompletionKind::Constant,
                    label: name.clone(),
                    apply: None,
                    detail: None,
                });
            }
        }

        for (name, binding) in globals(self.world, self.leaf).iter() {
            if let Ok(value) = binding.read(self.binding_guard())
                && filter(value)
                && !defined.contains_key(name)
            {
                self.value_completion_full(Some(name.clone()), value, parens, None, None);
            }
        }
    }

    fn binding_guard(&self) -> SilentBindingGuard {
        self.world.silent_binding_guard()
    }
}

/// What kind of parentheses to autocomplete for a function.
enum BracketMode {
    /// Round parenthesis, with the cursor within: `(|)`.
    RoundWithin,
    /// Round parenthesis, with the cursor after them: `()|`.
    RoundAfter,
    /// Round parenthesis, with newlines and indent.
    RoundNewline,
    /// Square brackets, with the cursor within: `[|]`.
    SquareWithin,
}

impl BracketMode {
    fn of(func: &Func) -> Self {
        // If we have no parameters or only the self one, it's friendlier to put
        // the cursor after the method call.
        if func.params().all(|param| param.name() == Some("self")) {
            return Self::RoundAfter;
        }

        match func.name() {
            Some(
                "emph" | "footnote" | "quote" | "strong" | "highlight" | "overline"
                | "underline" | "smallcaps" | "strike" | "sub" | "super",
            ) => Self::SquareWithin,
            Some("colbreak" | "parbreak" | "linebreak" | "pagebreak") => Self::RoundAfter,
            Some("figure" | "table" | "grid" | "stack") => Self::RoundNewline,
            _ => Self::RoundWithin,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Borrow;
    use std::collections::BTreeSet;

    use typst::foundations::AsOutput;
    use typst_layout::PagedDocument;

    use super::{Completion, CompletionKind, autocomplete};
    use crate::tests::{FilePos, TestWorld, WorldLike};

    /// Quote a string.
    macro_rules! q {
        ($s:literal) => {
            concat!("\"", $s, "\"")
        };
    }

    type Response = Option<(usize, Vec<Completion>)>;

    trait ResponseExt {
        fn completions(&self) -> &[Completion];
        fn labels(&self) -> BTreeSet<&str>;
        fn must_be_empty(&self) -> &Self;
        fn must_include<'a>(&self, includes: impl IntoIterator<Item = &'a str>) -> &Self;
        fn must_exclude<'a>(&self, excludes: impl IntoIterator<Item = &'a str>) -> &Self;
        fn at(&self, label: &str) -> &Completion;
    }

    impl ResponseExt for Response {
        fn completions(&self) -> &[Completion] {
            match self {
                Some((_, completions)) => completions.as_slice(),
                None => &[],
            }
        }

        fn labels(&self) -> BTreeSet<&str> {
            self.completions().iter().map(|c| c.label.as_str()).collect()
        }

        #[track_caller]
        fn must_be_empty(&self) -> &Self {
            let labels = self.labels();
            assert!(
                labels.is_empty(),
                "expected no suggestions (got {labels:?} instead)"
            );
            self
        }

        #[track_caller]
        fn must_include<'a>(&self, includes: impl IntoIterator<Item = &'a str>) -> &Self {
            let labels = self.labels();
            for item in includes {
                assert!(
                    labels.contains(item),
                    "{item:?} was not contained in {labels:?}",
                );
            }
            self
        }

        #[track_caller]
        fn must_exclude<'a>(&self, excludes: impl IntoIterator<Item = &'a str>) -> &Self {
            let labels = self.labels();
            for item in excludes {
                assert!(
                    !labels.contains(item),
                    "{item:?} was wrongly contained in {labels:?}",
                );
            }
            self
        }

        #[track_caller]
        fn at(&self, label: &str) -> &Completion {
            self.completions()
                .iter()
                .find(|c| c.label == label)
                .unwrap_or_else(|| panic!("found no completion for {label:?}"))
        }
    }

    trait CompletionExt {
        fn must_apply_as<'a>(&self, apply: impl Into<Option<&'a str>>) -> &Self;
        fn must_have_detail<'a>(&self, detail: impl Into<Option<&'a str>>) -> &Self;
    }

    impl CompletionExt for Completion {
        #[track_caller]
        fn must_apply_as<'a>(&self, apply: impl Into<Option<&'a str>>) -> &Self {
            assert_eq!(self.apply.as_deref(), apply.into());
            self
        }

        #[track_caller]
        fn must_have_detail<'a>(&self, detail: impl Into<Option<&'a str>>) -> &Self {
            assert_eq!(self.detail.as_deref(), detail.into());
            self
        }
    }

    #[track_caller]
    fn test(world: impl WorldLike, pos: impl FilePos) -> Response {
        let world = world.acquire();
        let world = world.borrow();
        let doc = typst::compile::<PagedDocument>(world).output.ok();
        test_with_doc(world, pos, doc.as_ref(), true)
    }

    #[track_caller]
    fn test_implicit(world: impl WorldLike, pos: impl FilePos) -> Response {
        let world = world.acquire();
        let world = world.borrow();
        let doc = typst::compile::<PagedDocument>(world).output.ok();
        test_with_doc(world, pos, doc.as_ref(), false)
    }

    #[track_caller]
    fn test_with_addition(
        initial_text: &str,
        addition: &str,
        pos: impl FilePos,
    ) -> Response {
        let mut world = TestWorld::new(initial_text);
        let doc = typst::compile::<PagedDocument>(&world).output.ok();
        let end = world.main.text().len();
        world.main.edit(end..end, addition);
        test_with_doc(&world, pos, doc.as_ref(), true)
    }

    #[track_caller]
    fn test_with_doc(
        world: impl WorldLike,
        pos: impl FilePos,
        output: Option<impl AsOutput>,
        explicit: bool,
    ) -> Response {
        let world = world.acquire();
        let world = world.borrow();
        let (source, cursor) = pos.resolve(world);
        autocomplete(world, output, &source, cursor, explicit)
    }

    #[test]
    fn test_autocomplete_string_interpolation() {
        test("#let value = 1\n#\"a \\(va)\"", -3).must_include(["value"]);
        test("#\"a \\(\"b \\(i)\")\"", -5).must_include(["int"]);
        test("#\"a \\(1", 0);
    }

    #[test]
    fn test_autocomplete_hash_expr() {
        test("#", -1).must_include([
            "int",
            "if conditional",
            "if-is conditional",
            "match expression",
            "try-catch expression",
            "while-is loop",
        ]);
        test("#i", -1).must_include(["int", "if conditional"]);
        test("$#$", -2).must_include(["int", "if conditional"]);
        test("$#i$", -2).must_include(["int", "if conditional"]);
    }

    #[test]
    fn test_autocomplete_revoke_rule() {
        test("#revoke ", -1)
            .must_include(["heading", "raw"])
            .must_exclude(["calc", "int"])
            .at("raw")
            .must_apply_as(None);
    }

    #[test]
    fn test_autocomplete_unset_rule() {
        test("#", -1).must_include(["unset rule"]);
        test("#unset ", -1)
            .must_include(["heading", "text"])
            .must_exclude(["calc", "int"])
            .at("text")
            .must_apply_as(None);
        test("#{ unset }", -2)
            .must_include(["heading", "text"])
            .must_exclude(["calc"]);
        test("#show heading: unset ", -1).must_include(["text"]);
        test("#unset te", -1)
            .must_include(["text"])
            .must_exclude(["calc"])
            .at("text")
            .must_apply_as(None);
        test("#unset text()", -2)
            .must_include(["fill", "size"])
            .must_exclude(["body", "text", "fill: "])
            .at("fill")
            .must_apply_as(None);
        test("#unset text(fill, )", -2)
            .must_include(["size"])
            .must_exclude(["fill"]);
        test("#unset block()", -2)
            .must_include(["above"])
            .must_exclude(["spacing"]);
        test("#unset std.text(fi)", -2).must_include(["fill"]);
        test("#x.unset ", -1).must_exclude(["text"]);
    }

    #[test]
    fn test_autocomplete_accessor_fields() {
        let people = "#let people = ((name: \"a\", age: 1), (name: \"b\", boss: none))\n";
        test(format!("{people}#repr(people.map(.))").as_str(), -3)
            .must_include(["name", "age", "boss", "len"])
            .must_exclude(["push", "first"]);
        test(format!("{people}#repr(people.map(.na))").as_str(), -3)
            .must_include(["name", "age"]);
        test(format!("{people}#repr(people.sorted(key: .))").as_str(), -3)
            .must_include(["age"]);
        test(format!("{people}#repr(people.map(.name.))").as_str(), -3)
            .must_include(["capitalize", "upper", "len"])
            .must_exclude(["age"]);
        test(format!("{people}#repr(people.map(.name.cap))").as_str(), -3)
            .must_include(["capitalize"])
            .must_exclude(["age"]);
        test(format!("{people}#repr(people.map(.name?.))").as_str(), -3)
            .must_include(["upper"]);
        // A call in the path completes by the method's return type.
        test(format!("{people}#repr(people.map(.name.trim().))").as_str(), -3)
            .must_include(["capitalize", "len"])
            .must_exclude(["with", "where"]);
        test(format!("{people}#repr(people.map(.name.trim().le))").as_str(), -3)
            .must_include(["len"])
            .must_exclude(["length"]);
        // Calls chain by return type: str.split gives an array.
        test(
            format!("{people}#repr(people.map(.name.trim().split(\",\").))").as_str(),
            -3,
        )
        .must_include(["first", "join"])
        .must_exclude(["capitalize"]);
        test(
            format!("{people}#repr(people.map(.name.trim().split(\",\").rev().))")
                .as_str(),
            -3,
        )
        .must_include(["join"]);
        test(
            format!("{people}#repr(people.map(.name.trim().upper().rev().))").as_str(),
            -3,
        )
        .must_include(["capitalize"]);
        // Calls on known values are evaluated.
        let nested = "#let people = ((\"a\", \"b\"), (\"c\",))\n";
        test(format!("{nested}#repr(people.map(.first().))").as_str(), -3)
            .must_include(["capitalize", "len"]);
        test(format!("{nested}#repr(people.map(.at(0).))").as_str(), -3)
            .must_include(["capitalize"]);
        let tags = "#let people = ((name: \"a\", tags: (\"x\", \"y\")),)\n";
        test(format!("{tags}#repr(people.map(.tags.first().))").as_str(), -3)
            .must_include(["capitalize"]);
        let rows = "#let rows = (((name: \"a\"),),)\n";
        test(format!("{rows}#repr(rows.map(.first().))").as_str(), -3)
            .must_include(["name"]);
        test(format!("{rows}#repr(rows.map(.first().na))").as_str(), -3)
            .must_include(["name"]);
        // Non-literal arguments and mutating methods are not evaluated.
        test(format!("{nested}#let i = 0\n#repr(people.map(.at(i).))").as_str(), -3)
            .must_exclude(["length"]);
        test(format!("{nested}#repr(people.map(.pop().))").as_str(), -3)
            .must_exclude(["length"]);
        let custom = "#type point(_ x: int, y: int) {\n  \
                      let label(p) = str(p.x) + \"!\"\n  \
                      let both(p) = (a: p.x, b: p.y)\n}\n\
                      #let pts = (point(3, y: 4),)\n";
        test(format!("{custom}#repr(pts.map(.label().))").as_str(), -3)
            .must_include(["capitalize"]);
        test(format!("{custom}#repr(pts.map(.both().))").as_str(), -3)
            .must_include(["a", "b"]);
        // The target is traced despite the earlier evaluation error, and does
        // not fall back to generic completions.
        let broken = "#let people = ((name: \"a\"),)\n\
                      #repr(people.map(.name).capitalize())\n\
                      #repr(people.map(.na))";
        test(broken, -3)
            .must_include(["name"])
            .must_exclude(["length", "label"]);
    }

    #[test]
    fn test_autocomplete_after_eval_error() {
        let err = "#let people = ((name: \"a\"),)\n\
                   #repr(people.map(.name).capitalize())\n";
        test(format!("{err}#people.").as_str(), -1).must_include(["first", "len"]);
        test(format!("{err}#let s = \"x\"\n#s.").as_str(), -1)
            .must_include(["len", "capitalize"]);

        // Unconditional double recursion must still fail fast. Debug builds
        // need more than the default test stack to reach the depth limit.
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(|| {
                test("#let f(n) = { f(n) + f(n) }\n#f(1)\n#let s = \"x\"\n#s.", -1);
            })
            .unwrap()
            .join()
            .unwrap();

        // The catch block still runs while tracing.
        test(
            "#try { panic(\"x\") } catch err { let m = err.message; m }\n#let s = \"x\"\n#s.",
            -1,
        )
        .must_include(["len"]);
        test("#try { panic(\"x\") } catch err { err. }", -3).must_include(["message"]);
    }

    #[test]
    fn test_autocomplete_accessor_chain() {
        let code = "#let people = ((name: \"flo\"), (name: \"peter\"))\n\
                    #repr(people.map(.name).map(.))";
        test(code, -3).must_include(["capitalize", "upper", "len"]);
    }

    #[test]
    fn test_autocomplete_any_argument() {
        test("#let people = 1\n#repr(pe)", -2).must_include(["people", "int"]);
        test("#let people = 1\n#repr()", -2).must_include(["people"]);
    }

    #[test]
    fn test_autocomplete_array_method() {
        test("#().", -1).must_include(["insert", "remove", "len", "all"]);
        test("#{ let x = (1, 2, 3); x. }", -3).must_include(["at", "push", "pop"]);
    }

    /// Instances of custom types complete their type's functions, the methods
    /// of content, and their fields.
    #[test]
    fn test_autocomplete_custom_type() {
        let text = "#type point(x, y) { let norm(p) = p.x }\n#point(1, 2).";
        test(text, -1).must_include(["norm", "fields", "func", "x", "y"]);
    }

    /// Set rules on custom types complete their settable fields.
    #[test]
    fn test_autocomplete_custom_type_set_rule() {
        let text = "#type callout(body, kind = \"info\")\n#set callout()";
        test(text, -2).must_include(["kind"]).must_exclude(["body"]);
        test("#type callout(body, kind = \"info\")\n#set ", -1).must_include(["callout"]);
    }

    /// Unset rules on custom types complete the type and its settable fields.
    #[test]
    fn test_autocomplete_custom_type_unset_rule() {
        let def = "#type callout(body, kind = \"info\", size = 1pt)\n";
        test(format!("{def}#unset callout()").as_str(), -2)
            .must_include(["kind", "size"])
            .must_exclude(["body"]);
        test(format!("{def}#unset callout(kind, )").as_str(), -2)
            .must_include(["size"])
            .must_exclude(["kind"]);
        test(format!("{def}#unset ").as_str(), -1).must_include(["callout"]);
        test(format!("{def}#unset cal").as_str(), -1).must_include(["callout"]);

        let world = TestWorld::new("#import \"lib.typ\": callout\n#unset ")
            .with_source("lib.typ", def);
        test(&world, -1).must_include(["callout"]);
    }

    /// Get rules on custom types complete their settable fields.
    #[test]
    fn test_autocomplete_custom_type_get_rule() {
        let text = "#type callout(body, kind = \"info\")\n#context callout.";
        test(text, -1).must_include(["kind"]).must_exclude(["body"]);
    }

    /// Test that extra spaces before a '.' don't cause autocompletion in markup
    /// or math.
    #[test]
    fn test_autocomplete_dot_whitespace() {
        test("#() .", -1).must_exclude(["insert", "remove", "len", "all"]);
        test("#{() .}", -2).must_include(["insert", "remove", "len", "all"]);
        test("$#() .$", -2).must_exclude(["insert", "remove", "len", "all"]);
        test("$std.array .$", -2).must_exclude(["insert", "remove", "len", "all"]);
        test("#() .a", -1).must_exclude(["insert", "remove", "len", "all"]);
        test("#{() .a}", -2).must_include(["at", "any", "all"]);
        test("$std.array .a$", -2).must_exclude(["insert", "remove", "len", "all"]);
    }

    /// Test that autocomplete in math uses the correct global scope.
    #[test]
    fn test_autocomplete_math_scope() {
        test("$#col$", -2).must_include(["colbreak"]).must_exclude(["colon"]);
        test("$col$", -2).must_include(["colon"]).must_exclude(["colbreak"]);
        test("$(col)$", -3).must_include(["colon"]).must_exclude(["colbreak"]);
        test("$1/col$", -2).must_include(["colon"]).must_exclude(["colbreak"]);
    }

    /// Basic tests for field access autocompletion in code and math.
    #[test]
    fn test_autocomplete_field_access() {
        test("#assert.", -1).must_include(["eq", "ne"]);
        test("$#assert.$", -2).must_include(["eq", "ne"]);
        // Note that we still include `ne` even though we've started typing.
        test("#assert.e", -1).must_include(["eq", "ne"]);
        test("#(assert.e)", -2).must_include(["eq", "ne"]);
        test("$#assert.e$", -2).must_include(["eq", "ne"]);
        test("$#std.assert.e$", -2)
            .must_include(["eq", "ne"])
            .must_exclude(["lt"]);
        test("$std.assert.e$", -2)
            .must_include(["eq", "ne"])
            .must_exclude(["lt"]);
    }

    /// Field access in code that never runs, where tracing finds no value,
    /// completes from the standard library.
    #[test]
    fn test_autocomplete_field_access_dead_code() {
        for text in ["#let f(n) = calc.", "#let f(n) = calc.sq"] {
            test(text, -1)
                .must_include(["sqrt", "pow"])
                .must_exclude(["square", "smartquote"]);
        }
    }

    const PUNKT: &str = "#type punkt(_ x: int | float, _ y: int | float) {
  /// The distance to the origin.
  let length(p) = calc.sqrt(p.x * p.x + p.y * p.y)
  let origin = punkt(0, 0)
";

    /// Completes `text` at the end of its last occurrence of `access`.
    #[track_caller]
    fn test_after(text: &str, access: &str) -> Response {
        test(text, (text.rfind(access).unwrap() + access.len()) as isize)
    }

    /// The first parameter of a function in the body of a type is an instance
    /// of it, so it completes the type's fields and methods even when the
    /// function is never called.
    #[test]
    fn test_autocomplete_type_def_instance_dead_code() {
        let text = format!("{PUNKT}  let scale(p, f) = p.\n}}");
        let res = test_after(&text, "p.");
        res.must_include(["x", "y", "length", "scale", "fields"])
            .must_exclude(["origin", "sqrt"]);
        res.at("x").must_have_detail("int | float").must_apply_as(None);
        res.at("length")
            .must_have_detail("The distance to the origin.")
            .must_apply_as("length()${}");
        res.at("scale").must_apply_as("scale(${})");

        let text = format!("{PUNKT}  let scale(p, f) = p.le\n}}");
        test_after(&text, "p.le").must_include(["x", "y", "length"]);
    }

    /// Other parameters are instances of a type only when their type hint
    /// names it.
    #[test]
    fn test_autocomplete_type_def_instance_hint() {
        let text = format!("{PUNKT}  let dist(p, q) = q.\n}}");
        test_after(&text, "q.").must_exclude(["x", "y", "length"]);

        let text = format!("{PUNKT}  let dist(p, _ q: punkt) = q.\n}}");
        test_after(&text, "q.").must_include(["x", "y", "length"]);

        let text = format!("{PUNKT}}}\n#let f(_ q: punkt) = q.");
        test_after(&text, "q.").must_include(["x", "y", "length"]);

        let text = format!("{PUNKT}}}\n#let f(q, r: punkt = none) = r.x");
        test_after(&text, "r.x").must_include(["x", "y", "length"]);

        let text = format!("{PUNKT}}}\n#let f(_ q: int) = q.");
        test_after(&text, "q.").must_exclude(["x", "y", "length"]);
    }

    /// A traced value takes precedence over the syntactic instance type.
    #[test]
    fn test_autocomplete_type_def_instance_traced() {
        let text = format!("{PUNKT}  let first(p) = p.\n}}\n#punkt.first((1, 2))");
        test_after(&text, "p.")
            .must_include(["len", "push"])
            .must_exclude(["x", "length"]);
    }

    /// A traced instance of a type completes its methods like the syntactic
    /// path does: a method that takes only the instance gets its parentheses
    /// with the cursor after them.
    #[test]
    fn test_autocomplete_type_def_instance_traced_apply() {
        let text = format!("{PUNKT}  let scale(p, f) = p\n}}\n#let p = punkt(3, 4)\n#p.");
        let res = test_after(&text, "#p.");
        res.must_include(["x", "length", "scale"]);
        res.at("length").must_apply_as("length()${}");
        res.at("scale").must_apply_as("scale(${})");
    }

    /// Completes `text` at the end of its last occurrence of `access`, with
    /// `PUNKT` in the file `typen.typ`.
    #[track_caller]
    fn test_imported(text: &str, access: &str) -> Response {
        let world =
            TestWorld::new(text).with_source("typen.typ", &format!("{PUNKT}}}\n"));
        test(&world, (text.rfind(access).unwrap() + access.len()) as isize)
    }

    /// A type hint can name a type imported from another file, by name or
    /// through its module.
    #[test]
    fn test_autocomplete_type_def_instance_imported() {
        for text in [
            "#import \"typen.typ\": punkt\n#let f(_ q: punkt) = q.",
            "#import \"typen.typ\": *\n#let f(_ q: punkt) = q.",
            "#import \"typen.typ\"\n#let f(_ q: typen.punkt) = q.",
            "#import \"typen.typ\" as t\n#let f(_ q: t.punkt) = q.",
            "#import \"typen.typ\": punkt as p\n#let f(_ q: p) = q.",
        ] {
            let res = test_imported(text, "q.");
            res.must_include(["x", "y", "length", "fields"])
                .must_exclude(["origin", "sqrt"]);
            res.at("length")
                .must_have_detail("The distance to the origin.")
                .must_apply_as("length()${}");
        }

        test_imported("#import \"typen.typ\"\n#let f(_ q: punkt) = q.", "q.")
            .must_exclude(["x", "length"]);
    }

    /// A type hint that is a union completes the members of the custom types
    /// in it.
    #[test]
    fn test_autocomplete_type_def_instance_union() {
        for hint in [
            "punkt | none",
            "none | punkt",
            "(punkt | none)",
            "(none | (auto | punkt)) | int",
        ] {
            let text = format!("{PUNKT}}}\n#let f(_ q: {hint}) = q.");
            test_after(&text, "q.").must_include(["x", "y", "length"]);
        }

        let text = format!("{PUNKT}}}\n#let f(r: punkt | none = none) = r.");
        test_after(&text, "r.").must_include(["x", "y", "length"]);

        let text = "#import \"typen.typ\"\n#let f(_ q: typen.punkt | none) = q.";
        test_imported(text, "q.").must_include(["x", "y", "length"]);

        let text = format!("{PUNKT}}}\n#let f(_ q: int | str) = q.");
        test_after(&text, "q.").must_exclude(["x", "y", "length"]);
    }

    /// A type hint that names several custom types completes the members of
    /// all of them, once each.
    #[test]
    fn test_autocomplete_type_def_instance_several() {
        let text = format!(
            "{PUNKT}}}\n#type kreis(x, r) {{ let area(k) = k.r }}\n\
             #let f(_ q: punkt | kreis) = q."
        );
        let res = test_after(&text, "q.");
        res.must_include(["x", "y", "r", "length", "area"]);
        let xs = res.completions().iter().filter(|c| c.label == "x").count();
        assert_eq!(xs, 1);
    }

    /// An optional access, `?.`, completes fields like a plain dot, in code,
    /// in markup, and in code that never runs.
    #[test]
    fn test_autocomplete_optional_access() {
        let text = "#let d = (alpha: 1, beta: 2)\n";
        for (code, access) in [("#d?.", "d?."), ("#d?.al", "d?.al"), ("#{ d?. }", "d?.")]
        {
            test_after(&format!("{text}{code}"), access)
                .must_include(["alpha", "beta"])
                .must_exclude(["calc"]);
        }

        test("#assert?.", -1).must_include(["eq", "ne"]);
        test("#(assert?.e)", -2).must_include(["eq", "ne"]);
        for text in ["#let f(n) = calc?.", "#let f(n) = calc?.sq"] {
            test(text, -1)
                .must_include(["sqrt", "pow"])
                .must_exclude(["square", "smartquote"]);
        }

        let text = format!("{PUNKT}  let scale(p, f) = p?.\n}}");
        test_after(&text, "p?.").must_include(["x", "y", "length", "scale"]);
    }

    /// An optional type hint, `punkt?`, makes a parameter an instance of the
    /// type, like the union `punkt | none`.
    #[test]
    fn test_autocomplete_type_def_instance_optional() {
        for hint in ["punkt?", "(punkt)?", "(punkt | int)?", "punkt? | int"] {
            for access in ["q.", "q?."] {
                let text = format!("{PUNKT}}}\n#let f(_ q: {hint}) = {access}");
                test_after(&text, access).must_include(["x", "y", "length"]);
            }
        }

        let text = format!("{PUNKT}}}\n#let f(r: punkt? = none) = r?.");
        test_after(&text, "r?.").must_include(["x", "y", "length"]);

        let text = format!("{PUNKT}  let near(p, _ q: punkt?) = q?.\n}}");
        test_after(&text, "q?.").must_include(["x", "y", "length"]);

        let text = format!("{PUNKT}}}\n#let f(_ q: int?) = q?.");
        test_after(&text, "q?.").must_exclude(["x", "y", "length"]);
    }

    /// A name bound in the code has precedence over a standard library
    /// definition of the same name.
    #[test]
    fn test_autocomplete_field_access_dead_code_shadowed() {
        test("#let f(calc) = calc.", -1).must_exclude(["sqrt", "pow"]);
        test("#let calc = (a: 1)\n#let f() = calc.", -1).must_exclude(["sqrt"]);
    }

    /// Test autocomplete inside math function call arguments.
    #[test]
    fn test_autocomplete_math_func_call() {
        test("$f(#pi)$", -3).must_include(["box"]).must_exclude(["pi"]);
        test("$f(pi)$", -3).must_include(["pi"]).must_exclude(["box"]);
        test("$pi()$", -4).must_include(["pi"]).must_exclude(["box"]);
        test("$pi(pi)$", -3).must_include(["pi"]).must_exclude(["box"]);
        test("$vec(pi)$", -3).must_include(["pi"]).must_exclude(["box"]);
        test("$vec(size:pi)$", -3).must_include(["pi"]).must_exclude(["box"]);
        test("$vec(..pi)$", -3).must_include(["pi"]).must_exclude(["box"]);
    }

    /// Test dict field autocompletion in code and math.
    #[test]
    fn test_autocomplete_dict_fields() {
        let with = |text| &*format!("#let dict = (a: (c: 1), b: 2); {text}").leak();
        test(with("#dict."), -1)
            .must_include(["a", "b", "keys"])
            .must_exclude(["c"]);
        test(with("$dict.$"), -2)
            .must_include(["a", "b", "keys"])
            .must_exclude(["c"]);
        test(with("#dict.b."), -1)
            .must_include(["bit-or"])
            .must_exclude(["c"]);
        test(with("$dict.b.$"), -2)
            .must_include(["bit-or"])
            .must_exclude(["c"]);
        test(with("#dict.a."), -1)
            .must_include(["c", "keys"])
            .must_exclude(["b"]);
        test(with("$dict.a.$"), -2)
            .must_include(["c", "keys"])
            .must_exclude(["b"]);
        test(with("#dict.a.c."), -1).must_include(["bit-or"]);
        test(with("$dict.a.c.$"), -2).must_include(["bit-or"]);
    }

    /// Test argument field autocompletion in code and math.
    #[test]
    fn test_autocomplete_argument_fields() {
        let with = |text| {
            &*format!("#let args = arguments(0, a: arguments(c: 1), b: 2); {text}").leak()
        };
        test(with("#args."), -1)
            .must_include(["a", "b", "pos", "named"])
            .must_exclude(["c"]);
        test(with("$args.$"), -2)
            .must_include(["a", "b", "pos", "named"])
            .must_exclude(["c"]);
        test(with("#args.b."), -1)
            .must_include(["bit-or"])
            .must_exclude(["c"]);
        test(with("$args.b.$"), -2)
            .must_include(["bit-or"])
            .must_exclude(["c"]);
        test(with("#args.at(0)."), -1).must_include(["bit-or"]);
        test(with("#args.a."), -1)
            .must_include(["c", "pos", "named"])
            .must_exclude(["b"]);
        test(with("$args.a.$"), -2)
            .must_include(["c", "pos", "named"])
            .must_exclude(["b"]);
        test(with("#args.a.c."), -1).must_include(["bit-or"]);
        test(with("$args.a.c.$"), -2).must_include(["bit-or"]);
    }

    /// Test that the `before_window` doesn't slice into invalid byte
    /// boundaries.
    #[test]
    fn test_autocomplete_before_window_char_boundary() {
        test("😀😀     #text(font: \"\")", -3);
    }

    /// Ensure that autocompletion for `#cite(|)` completes bibligraphy labels,
    /// but no other labels.
    #[test]
    fn test_autocomplete_cite_function() {
        // First compile a working file to get a document.
        let mut world =
            TestWorld::new("#bibliography(\"works.bib\") <bib>").with_asset("works.bib");
        let doc = typst::compile::<PagedDocument>(&world).output.ok();

        // Then, add the invalid `#cite` call. Had the document been invalid
        // initially, we would have no populated document to autocomplete with.
        let end = world.main.text().len();
        world.main.edit(end..end, " #cite()");

        test_with_doc(&world, -2, doc.as_ref(), true)
            .must_include(["netwok", "glacier-melt", "supplement"])
            .must_exclude(["bib"]);
    }

    #[test]
    fn test_autocomplete_ref_function() {
        test_with_addition("x<test>", " #ref(<)", -2).must_include(["test"]);
    }

    #[test]
    fn test_autocomplete_ref_shorthand() {
        test_with_addition("x<test>", " @", -1).must_include(["test"]);
    }

    #[test]
    fn test_autocomplete_ref_shorthand_with_partial_identifier() {
        test_with_addition("x<test>", " @te", -1).must_include(["test"]);
    }

    #[test]
    fn test_autocomplete_ref_identical_labels_returns_single_completion() {
        let result = test_with_addition("x<test> y<test>", " @t", -1);
        let completions = result.completions();
        let label_count =
            completions.iter().filter(|c| c.kind == CompletionKind::Label).count();
        assert_eq!(label_count, 1);
    }

    /// Test what kind of brackets we autocomplete for function calls depending
    /// on the function and existing parens.
    #[test]
    fn test_autocomplete_bracket_mode() {
        test("#", 1).at("list").must_apply_as("list(${})");
        test("#", 1).at("linebreak").must_apply_as("linebreak()${}");
        test("#", 1).at("strong").must_apply_as("strong[${}]");
        test("#", 1).at("footnote").must_apply_as("footnote[${}]");
        test("#", 1).at("figure").must_apply_as("figure(\n  ${}\n)");
        test("#", 1).at("table").must_apply_as("table(\n  ${}\n)");
        test("#()", 1).at("list").must_apply_as(None);
        test("#[]", 1).at("strong").must_apply_as(None);
        test("$$", 1).at("overline").must_apply_as("overline(${})");
    }

    /// Test that we only complete positional parameters if they aren't
    /// already present.
    #[test]
    fn test_autocomplete_positional_param() {
        // No string given yet.
        test("#numbering()", -2).must_include(["string", "integer"]);
        // String is already given.
        test("#numbering(\"foo\", )", -2)
            .must_include(["integer"])
            .must_exclude(["string"]);
        // Integer is already given, but numbering is variadic.
        test("#numbering(\"foo\", 1, )", -2)
            .must_include(["integer"])
            .must_exclude(["string"]);
        // After argument list no completions.
        test("#numbering()", -1).must_exclude(["string"]);
    }

    /// Test that autocompletion for values of known type picks up nested
    /// values.
    #[test]
    fn test_autocomplete_value_filter() {
        let world = TestWorld::new("#import \"design.typ\": clrs; #rect(fill: )")
            .with_source(
                "design.typ",
                "#let clrs = (a: red, b: blue); #let nums = (a: 1, b: 2)",
            );

        test(&world, -2)
            .must_include(["clrs", "aqua"])
            .must_exclude(["nums", "a", "b"]);
    }

    #[test]
    fn test_autocomplete_packages() {
        test("#import \"@\"", -2).must_include([q!("@preview/example:0.1.0")]);
    }

    #[test]
    fn test_autocomplete_file_path() {
        let world = TestWorld::new("#include \"\"")
            .with_source("utils.typ", "")
            .with_source("content/a.typ", "#image()")
            .with_source("content/b.typ", "#csv(\"\")")
            .with_source("content/c.typ", "#include \"\"")
            .with_source("content/d.typ", "#pdf.attach(\"\")")
            .with_source("content/e.typ", "#math.attach(\"\")")
            .with_source("content/f.typ", "#read(\"\")")
            .with_asset_at("assets/tiger.jpg", "tiger.jpg")
            .with_asset_at("assets/rhino.png", "rhino.png")
            .with_asset_at("data/example.csv", "example.csv");

        test(&world, -2)
            .must_include([q!("content/a.typ"), q!("content/b.typ"), q!("utils.typ")])
            .must_exclude([q!("assets/tiger.jpg")]);

        test(&world, ("content/a.typ", -2))
            .must_include([q!("../assets/tiger.jpg"), q!("../assets/rhino.png")])
            .must_exclude([q!("../data/example.csv"), q!("b.typ")]);

        test(&world, ("content/b.typ", -3)).must_include([q!("../data/example.csv")]);

        test(&world, ("content/c.typ", -2))
            .must_include([q!("../main.typ"), q!("a.typ"), q!("b.typ")])
            .must_exclude([q!("c.typ")]);

        test(&world, ("content/d.typ", -2))
            .must_include([q!("../assets/tiger.jpg"), q!("../data/example.csv")]);

        test(&world, ("content/e.typ", -2)).must_exclude([q!("../data/example.csv")]);

        test(&world, ("content/f.typ", -2))
            .must_include([
                q!("a.typ"),
                q!("../assets/tiger.jpg"),
                q!("../data/example.csv"),
            ])
            .must_exclude([q!("f.typ")]);
    }

    #[test]
    fn test_autocomplete_file_path_with_prefix() {
        let world = TestWorld::new("")
            .with_source("content/main.typ", "#read(\"a\")")
            .with_source("content/test1.typ", "#read(\"\")")
            .with_source("content/test2.typ", "#read(\"..\")")
            .with_source("content/test3.typ", "#read(\"../assets/r\")")
            .with_source("content/aux.typ", "")
            .with_asset_at("assets/tiger.jpg", "tiger.jpg")
            .with_asset_at("assets/rhino.png", "rhino.png");

        test(&world, ("content/main.typ", -3))
            .must_include([q!("aux.typ")])
            .must_exclude([q!("test.typ")]);

        test(&world, ("content/test1.typ", -3)).must_include([
            q!("aux.typ"),
            q!("../assets/tiger.jpg"),
            q!("../assets/tiger.jpg"),
        ]);

        test(&world, ("content/test2.typ", -3))
            .must_include([q!("../assets/rhino.png"), q!("../assets/tiger.jpg")])
            .must_exclude([q!("aux.typ")]);

        test(&world, ("content/test3.typ", -3))
            .must_include([q!("../assets/rhino.png")])
            .must_exclude([q!("aux.typ"), q!("../assets/tiger.jpg")]);
    }

    #[test]
    fn test_autocomplete_figure_snippets() {
        let res = test("#figure()", -2);
        res.at("image").must_apply_as("image(\"${}\"),");
        res.at("table").must_apply_as("table(\n  ${}\n),");

        test("#figure(cap)", -2).at("caption").must_apply_as("caption: [${}]");
    }

    #[test]
    fn test_autocomplete_import_items() {
        let world = TestWorld::new("#import \"other.typ\": ")
            .with_source("second.typ", "#import \"other.typ\": th")
            .with_source("other.typ", "#let this = 1; #let that = 2");

        test(&world, ("main.typ", 21))
            .must_include(["*", "this", "that"])
            .must_exclude(["figure"]);
        test(&world, ("second.typ", 23))
            .must_include(["this", "that"])
            .must_exclude(["*", "figure"]);
    }

    #[test]
    fn test_autocomplete_import_items_skip_private() {
        let lib = "#private let hidden = 1\n#let shown = 2\n#private let f() = 3";
        let world = TestWorld::new("#import \"lib.typ\": ")
            .with_source("lib.typ", lib)
            .with_source("field.typ", "#import \"lib.typ\"\n#lib.")
            .with_source("star.typ", "#import \"lib.typ\": *\n#");
        test(&world, ("main.typ", 19))
            .must_include(["shown"])
            .must_exclude(["hidden", "f"]);
        test(&world, ("field.typ", 23))
            .must_include(["shown"])
            .must_exclude(["hidden", "f"]);
        test(&world, ("star.typ", 22))
            .must_include(["shown"])
            .must_exclude(["hidden", "f"]);
    }

    #[test]
    fn test_autocomplete_private_in_same_file() {
        test("#private let hidden = 1\n#", -1).must_include(["hidden"]);
    }

    #[test]
    fn test_autocomplete_type_methods() {
        test("#\"hello\".", -1).must_include(["len", "contains"]);
        test("#table().", -1).must_exclude(["cell"]);
    }

    #[test]
    fn test_autocomplete_content_methods() {
        test("#show outline.entry: it => it.\n#outline()\n= Hi", 30)
            .must_include(["indented", "body", "page"]);
    }

    #[test]
    fn test_autocomplete_symbol_variants() {
        test("#sym.arrow.", -1)
            .must_include(["r", "dashed"])
            .must_exclude(["cases"]);
        test("$ arrow. $", -3)
            .must_include(["r", "dashed"])
            .must_exclude(["cases"]);
    }

    #[test]
    fn test_autocomplete_fonts() {
        test("#text(font:)", -2)
            .must_include([q!("Libertinus Serif"), q!("New Computer Modern Math")]);

        test("#show link: set text(font: )", -2)
            .must_include([q!("Libertinus Serif"), q!("New Computer Modern Math")]);

        test("#show math.equation: set text(font: )", -2)
            .must_include([q!("New Computer Modern Math")])
            .must_exclude([q!("Libertinus Serif")]);

        test("#show math.equation: it => { set text(font: )\nit }", -7)
            .must_include([q!("New Computer Modern Math")])
            .must_exclude([q!("Libertinus Serif")]);
    }

    #[test]
    fn test_autocomplete_typed_html() {
        test("#html.div(translate: )", -2)
            .must_include(["true", "false"])
            .must_exclude([q!("yes"), q!("no")]);
        test("#html.input(value: )", -2).must_include(["float", "string", "red", "blue"]);
        test("#html.div(role: )", -2).must_include([q!("alertdialog")]);
    }

    #[test]
    fn test_autocomplete_in_function_params_after_comma_and_colon() {
        let document = "#text(size: 12pt, [])";

        // After colon
        test(document, 11).must_include(["length"]);
        test_implicit(document, 11).must_include(["length"]);

        test(document, 12).must_include(["length"]);
        test_implicit(document, 12).must_include(["length"]);

        // After comma
        test(document, 17).must_include(["font"]);
        test_implicit(document, 17).must_be_empty();

        test(document, 18).must_include(["font"]);
        test_implicit(document, 18).must_include(["font"]);
    }

    #[test]
    fn test_autocomplete_in_list_literal() {
        let document = "#let val = 0\n#(1, \"one\")";

        // After opening paren
        test(document, 15).must_include(["color", "val"]);
        test_implicit(document, 15).must_be_empty();

        // After first element
        test(document, 16).must_be_empty();
        test_implicit(document, 16).must_be_empty();

        // After comma
        test(document, 17).must_include(["color", "val"]);
        test_implicit(document, 17).must_be_empty();

        test(document, 18).must_include(["color", "val"]);
        test_implicit(document, 18).must_be_empty();
    }

    #[test]
    fn test_autocomplete_in_dict_literal() {
        let document = "#let first = 0\n#(first: 1, second: one)";

        // After opening paren
        test(document, 17).must_be_empty();
        test_implicit(document, 17).must_be_empty();

        // After first key
        test(document, 22).must_be_empty();
        test_implicit(document, 22).must_be_empty();

        // After colon
        test(document, 23).must_include(["align", "first"]);
        test_implicit(document, 23).must_be_empty();

        test(document, 24).must_include(["align", "first"]);
        test_implicit(document, 24).must_be_empty();

        // After first value
        test(document, 25).must_be_empty();
        test_implicit(document, 25).must_be_empty();

        // After comma
        test(document, 26).must_be_empty();
        test_implicit(document, 26).must_be_empty();

        test(document, 27).must_be_empty();
        test_implicit(document, 27).must_be_empty();
    }

    #[test]
    fn test_autocomplete_in_destructuring() {
        let document = "#let value = 20\n#let (va: value) = (va: 10)";

        // At destructuring rename pattern source
        test(document, 24).must_be_empty();
        test_implicit(document, 24).must_be_empty();
    }

    #[test]
    fn test_autocomplete_user_function() {
        let world = TestWorld::new("#import \"lib.typ\"\n#lib.")
            .with_source("lib.typ", crate::tests::EXAMPLE_CLOSURE);
        let res = test(&world, -1);
        res.must_include(["foo"]);
        res.at("foo").must_have_detail("A useful function.");
    }

    #[test]
    fn test_autocomplete_type_hint() {
        let source = "#let f(_ x: \"left\" | \"right\" | none, size: length = 1pt) = x\n";
        test(format!("{source}#f()").as_str(), -2)
            .must_include(["\"left\"", "\"right\"", "none"])
            .must_exclude(["auto"]);
        test(format!("{source}#f(size: )").as_str(), -2).must_include(["length"]);
    }

    #[test]
    fn test_autocomplete_user_function_params() {
        let world = TestWorld::new("#import \"lib.typ\": *\n#foo()")
            .with_source("lib.typ", crate::tests::EXAMPLE_CLOSURE);
        let res = test(&world, -2);
        res.must_include(["forest", "tree"]);
        res.at("forest")
            .must_have_detail("forest = rgb(\"#123\")\n\nMore trees.");
        res.at("tree")
            .must_have_detail("tree = 1\n\nTree with three slashes.");
    }

    #[test]
    fn test_autocomplete_user_function_params_in_dead_code() {
        let source = "#let f(_ x: int, b: length = 1pt, h: float = 2.0) = x\n";
        let res = test(format!("{source}#if false {{ f() }}").as_str(), -4);
        res.must_include(["b", "h", "integer"]);
        res.at("b")
            .must_have_detail("b: length = 1pt")
            .must_apply_as("b: ${}");
        res.at("h").must_have_detail("h: float = 2.0");

        // Arguments that are already given are left out.
        test(format!("{source}#if false {{ f(1, b: 1pt, ) }}").as_str(), -4)
            .must_include(["h"])
            .must_exclude(["b", "integer"]);
    }

    #[test]
    fn test_autocomplete_user_function_param_docs_and_types() {
        let source = "#let f(\n  /// The width.\n  w: length = 1pt,\n) = w\n";
        test(format!("{source}#f()").as_str(), -2)
            .at("w")
            .must_have_detail("w: length = 1pt\n\nThe width.");
    }

    #[test]
    fn test_autocomplete_param_values_from_hints() {
        let source = "#let f(art: \"info\" | \"warn\" = \"info\", note: str? = none, \
                      size: length | auto = auto, flag: bool = false) = none\n";
        for (live, call) in [(true, "#f(ARG: )"), (false, "#if false { f(ARG: ) }")] {
            let at = if live { -2 } else { -4 };
            let doc = |arg: &str| format!("{source}{}", call.replace("ARG", arg));

            let res = test(doc("art").as_str(), at);
            res.must_include(["\"info\"", "\"warn\""])
                .must_exclude(["none", "auto"]);
            res.at("\"warn\"").must_have_detail("\"info\" | \"warn\"");

            let res = test(doc("note").as_str(), at);
            res.must_include(["none", "string"]).must_exclude(["auto"]);
            res.at("none").must_have_detail("str?");

            let res = test(doc("size").as_str(), at);
            res.must_include(["auto", "length"]).must_exclude(["none"]);
            res.at("auto").must_have_detail("length | auto");

            let res = test(doc("flag").as_str(), at);
            res.must_include(["false", "true"]);
            res.at("true").must_have_detail("bool");
        }
    }

    #[test]
    fn test_autocomplete_positional_value_from_hint() {
        let source = "#let f(_ art: \"info\" | \"warn\", _ n: int) = none\n";
        test(format!("{source}#if false {{ f() }}").as_str(), -4)
            .must_include(["\"info\"", "\"warn\"", "integer"]);
        test(format!("{source}#if false {{ f(\"info\", ) }}").as_str(), -4)
            .must_include(["integer"])
            .must_exclude(["\"info\""]);
    }

    #[test]
    fn test_autocomplete_type_decl_constructor_from_hint() {
        let source = "#type punkt(_ x: int, _ y: int)\n#let f(p: punkt? = none) = p\n";
        for (doc, at) in [
            (format!("{source}#f(p: )"), -2),
            (format!("{source}#if false {{ f(p: ) }}"), -4),
        ] {
            let res = test(doc.as_str(), at);
            res.must_include(["punkt", "none"]);
            res.at("punkt").must_apply_as("punkt(${})").must_have_detail("punkt?");
        }
    }

    #[test]
    fn test_autocomplete_type_decl_fields() {
        let source =
            "#type meldung(_ text: str, art: \"info\" | \"fehler\" = \"info\")\n";
        for (doc, at) in [
            (format!("{source}#meldung(\"a\", art: )"), -2),
            (format!("{source}#if false {{ meldung(art: ) }}"), -4),
            (format!("{source}#set meldung(art: )"), -2),
            (format!("{source}#if false {{ set meldung(art: ) }}"), -4),
        ] {
            let res = test(doc.as_str(), at);
            res.must_include(["\"info\"", "\"fehler\""]);
            res.at("\"fehler\"").must_have_detail("\"info\" | \"fehler\"");
        }

        // A set rule offers only the settable fields.
        for (doc, at) in [
            (format!("{source}#set meldung()"), -2),
            (format!("{source}#if false {{ set meldung() }}"), -4),
        ] {
            test(doc.as_str(), at)
                .must_include(["art"])
                .must_exclude(["text", "string"]);
        }
    }

    #[test]
    fn test_autocomplete_type_decl_hoisted() {
        // A type declared later in the file is known in a function before it.
        let decl = "\n#type meldung(_ text: str, art: \"info\" | \"fehler\" = \"info\") {\n  let laut(m) = m\n}";
        let doc = format!("#let f(_ m: meldung) = m.{decl}");
        test(doc.as_str(), -(decl.len() as isize) - 1)
            .must_include(["text", "art", "laut"]);
        let doc = format!("#let g() = meldung(art: ){decl}");
        test(doc.as_str(), -(decl.len() as isize) - 2).must_include(["\"fehler\""]);
    }

    #[test]
    fn test_autocomplete_declaration_snippets() {
        test("#{\n  \n}", -3)
            .must_include(["type declaration", "enum declaration"])
            .at("enum declaration")
            .must_apply_as("enum ${name}(${variants}) {\n\t${}\n}");
    }

    #[test]
    fn test_autocomplete_type_decl_method_params() {
        let source = "#type punkt(_ x: int, _ y: int) {\n  \
                      let verschoben(p, _ dx: int, dy: int = 0) = p\n}\n";
        test(format!("{source}#let f(_ q: punkt) = q.verschoben(1, )").as_str(), -2)
            .must_include(["dy"])
            .must_exclude(["dx", "p", "integer"]);
    }

    #[test]
    fn test_autocomplete_user_function_signature_detail() {
        let source =
            "// The area.\n#let area(_ b: length, _ h: float) -> length = b * h\n";
        test(format!("{source}#ar").as_str(), -1)
            .at("area")
            .must_have_detail("area(_ b: length, _ h: float) -> length\n\nThe area.");

        let source = "#type punkt(_ x: int, y: int = 0)\n";
        test(format!("{source}#pu").as_str(), -1)
            .at("punkt")
            .must_have_detail("punkt(_ x: int, y: int = 0) -> punkt");

        let world = TestWorld::new("#import \"lib.typ\": *\n#ar")
            .with_source("lib.typ", "#let area(_ b: length, h) -> length = b * h");
        test(&world, -1)
            .at("area")
            .must_have_detail("area(_ b: length, h) -> length");

        // Without types, the summary of the documentation is the detail.
        test("// Doubles.\n#let double(x) = 2 * x\n#dou", -1)
            .at("double")
            .must_have_detail("Doubles.");
    }

    const ART: &str = "#enum art(info, warnung, fehler) {\n  \
                       let ernst(a) = a != art.info\n  \
                       let stufe(a, _ n: int) = n\n}\n";

    #[test]
    fn test_autocomplete_enum_decl_variants() {
        test(format!("{ART}#art.").as_str(), -1)
            .must_include(["info", "warnung", "fehler", "ernst", "variants"]);
    }

    #[test]
    fn test_autocomplete_enum_decl_variant_members() {
        let res = test(format!("{ART}#art.info.").as_str(), -1);
        res.must_include(["ernst", "stufe", "name"])
            .must_exclude(["info", "fehler", "variants", "fields", "func"]);
        res.at("ernst").must_apply_as("ernst()${}");
        res.at("stufe").must_apply_as("stufe(${})");

        // A variant by its type hint, in a function that is never called.
        test(format!("{ART}#let f(_ a: art) = a.").as_str(), -1)
            .must_include(["ernst", "stufe", "name"])
            .must_exclude(["fields", "func"]);
    }

    #[test]
    fn test_autocomplete_enum_decl_from_hint() {
        let source = format!("{ART}#let f(a: art? = none) = a\n");
        for (doc, at) in [
            (format!("{source}#f(a: )"), -2),
            (format!("{source}#if false {{ f(a: ) }}"), -4),
        ] {
            let res = test(doc.as_str(), at);
            res.must_include(["art.info", "art.warnung", "art.fehler", "none"]);
            res.at("art.fehler").must_have_detail("art?");
        }

        // Fields of a type declared with `type`, in set rules too.
        let source = format!("{ART}#type meldung(body, art: art = art.info)\n");
        for (doc, at) in [
            (format!("{source}#set meldung(art: )"), -2),
            (format!("{source}#if false {{ set meldung(art: ) }}"), -4),
        ] {
            test(doc.as_str(), at).must_include(["art.info", "art.fehler"]);
        }

        // An enum from another file.
        let world = TestWorld::new("#import \"lib.typ\": *\n#let f(_ a: art) = a\n#f()")
            .with_source("lib.typ", ART);
        test(&world, -2).must_include(["art.info", "art.fehler"]);
    }

    const FORM: &str = "#enum form(\n  kreis(_ r: length),\n  \
                        rechteck(_ b: length, h: length = 1cm, \
                        farbe: \"rot\" | \"blau\" = \"rot\"),\n  leer,\n) {\n  \
                        let flaeche(f) = 0\n  let skaliert(f, _ faktor: float) = f\n}\n";

    #[test]
    fn test_autocomplete_enum_decl_payload_variants() {
        let res = test(format!("{FORM}#form.").as_str(), -1);
        res.must_include(["kreis", "rechteck", "leer", "flaeche"]);
        res.at("kreis").must_have_detail("form.kreis(_ r: length) -> form");
        res.at("rechteck").must_have_detail(
            "form.rechteck(_ b: length, h: length = 1cm, farbe: \"rot\" | \"blau\" = \"rot\") -> form",
        );
    }

    #[test]
    fn test_autocomplete_enum_decl_payload_args() {
        for (doc, at) in [
            (format!("{FORM}#form.rechteck(1pt, )"), -2),
            (format!("{FORM}#let g(x) = form.rechteck(x, )"), -2),
        ] {
            test(doc.as_str(), at)
                .must_include(["h", "farbe"])
                .must_exclude(["b", "r"]);
        }
        test(format!("{FORM}#form.rechteck(1pt, farbe: )").as_str(), -2)
            .must_include(["\"rot\"", "\"blau\""]);

        // A set rule on a variant offers its settable fields.
        test(format!("{FORM}#set form.rechteck()").as_str(), -2)
            .must_include(["h", "farbe"])
            .must_exclude(["b"]);
    }

    #[test]
    fn test_autocomplete_enum_decl_payload_members() {
        let res = test(format!("{FORM}#form.kreis(2pt).").as_str(), -1);
        res.must_include(["r", "flaeche", "skaliert", "func", "fields"])
            .must_exclude(["kreis", "leer", "variants", "name"]);
        res.at("skaliert").must_apply_as("skaliert(${})");
        res.at("flaeche").must_apply_as("flaeche()${}");

        // By type hint, in a function that is never called.
        test(format!("{FORM}#let f(_ k: form.kreis) = k.").as_str(), -1)
            .must_include(["r", "flaeche", "func"])
            .must_exclude(["b", "name"]);
        test(format!("{FORM}#let f(_ k: form) = k.").as_str(), -1)
            .must_include(["r", "b", "h", "farbe", "name", "skaliert"]);
    }

    #[test]
    fn test_autocomplete_enum_decl_payload_from_hint() {
        let source = format!("{FORM}#let f(_ x: form) = x\n");
        for (doc, at) in
            [(format!("{source}#f()"), -2), (format!("{source}#if false {{ f() }}"), -4)]
        {
            let res = test(doc.as_str(), at);
            res.must_include(["form.kreis", "form.rechteck", "form.leer"]);
            res.at("form.kreis").must_apply_as("form.kreis(${})");
            res.at("form.leer").must_apply_as(None);
        }

        // A hint that names one variant.
        let source = format!("{FORM}#let f(_ x: form.kreis) = x\n");
        test(format!("{source}#if false {{ f() }}").as_str(), -4)
            .must_include(["form.kreis"])
            .must_exclude(["form.leer"]);
    }
    #[test]
    fn test_autocomplete_type_positions() {
        for (text, pos) in [
            ("#let f(x: ) = x", 10),
            ("#let f(x: ", -1),
            ("#let f() -> ", -1),
            ("#let v: ", -1),
            ("#if 1 is ", -1),
            ("#let f(x: int | ", -1),
            ("#enum e(a(x: ", -1),
        ] {
            test_implicit(text, pos)
                .must_include(["int", "str", "content", "none", "auto"])
                .must_exclude(["lorem", "calc", "if conditional"]);
        }
        test_implicit("#type point(_ x: int) {}\n#let f(_ p: ", -1)
            .must_include(["point"]);
        test_implicit("#let f(x: s) = x", 11)
            .must_include(["str"])
            .must_exclude(["lorem"]);
    }

    #[test]
    fn test_autocomplete_type_positions_legacy() {
        test_implicit("// @edition typst\n#let f(x: ) = x", -6).must_exclude(["int"]);
        test_implicit("#(x: )", -2).must_exclude(["int"]);
    }

    #[test]
    fn test_autocomplete_builtin_typed_param() {
        test("#let f(_ a: int) -> int = a.", -1)
            .must_include(["signum", "bit-and"])
            .must_exclude(["len"]);
        test("#let f(_ a: str | array) = a.", -1).must_include([
            "len",
            "starts-with",
            "flatten",
        ]);
    }

    #[test]
    fn test_autocomplete_caught_error() {
        test("#try { } catch e { e. }", -3)
            .must_include(["message", "hints", "errors", "keys"]);
    }

    #[test]
    fn test_autocomplete_match_path() {
        let enum_ = "#enum level(info, error)\n";
        for (text, pos) in [
            ("#match level.info { level. }", -3),
            ("#match level.info { level.", -1),
            ("#match level.info { level.i }", -3),
            ("#match level.info { level.info => 1, level. }", -3),
        ] {
            test(format!("{enum_}{text}").as_str(), pos)
                .must_include(["info", "error"])
                .must_exclude(["name"]);
        }
    }

    #[test]
    fn test_autocomplete_custom_instance_and_show_rules() {
        let point = "#type point(_ x: int, y: int = 0) {}\n";
        test(format!("{point}#point(1).").as_str(), -1).must_include(["x", "y"]);
        for rule in ["#show point: it => it.", "#show point.where(x: 1): it => it."] {
            test(format!("{point}{rule}").as_str(), -1).must_include(["x", "y"]);
        }
        test("#type point(_ x: int) { show: it => it. }", -3).must_include(["x"]);
    }

    #[test]
    fn test_autocomplete_positional_params_by_name() {
        let def = "#let greet(_ name: str, _ age: int?) = name\n";
        test(format!("{def}#greet()").as_str(), -2).must_include(["name", "age"]);
        test(format!("{def}#greet(name: \"a\", )").as_str(), -2)
            .must_include(["age"])
            .must_exclude(["name"]);
        test(format!("{def}#greet(\"a\", )").as_str(), -2).must_exclude(["name"]);
        test("// @edition typst\n#let f(key-param, key: 1) = 1\n#f()", -2)
            .must_include(["key"])
            .must_exclude(["key-param"]);
        test("#type person(_ name: str, title: str = \"\")\n#person()", -2)
            .must_include(["name", "title"]);
    }

    #[test]
    fn test_autocomplete_named_typed_params() {
        let def = "#let greet(name: str, age: int?) = name\n";
        let res = test(format!("{def}#greet()").as_str(), -2);
        res.must_include(["name", "age"]).must_exclude(["string"]);
        res.at("name").must_apply_as("name: ${}");
        test(format!("{def}#greet(name: \"a\", )").as_str(), -2)
            .must_include(["age"])
            .must_exclude(["name"]);
        test("#type person(_ name: str, age: int?)\n#set person()", -2)
            .must_include(["age"])
            .must_exclude(["name"]);
    }

    #[test]
    fn test_autocomplete_lint_ids() {
        test("// @allow ", -1).must_include(["maybe-none", "if-set"]);
        test("// @allow maybe-none, un", -1)
            .must_include(["unused-binding"])
            .must_exclude(["maybe-none"]);
        test("// @allow", -1).must_exclude(["maybe-none"]);
        test("// note ", -1).must_exclude(["maybe-none"]);
    }
}
