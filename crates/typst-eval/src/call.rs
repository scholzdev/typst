use comemo::{Tracked, TrackedMut};
use ecow::{EcoString, EcoVec, eco_format, eco_vec};
use typst_library::diag::{
    At, HintedStrResult, HintedString, SourceDiagnostic, SourceResult, Trace, Tracepoint,
    bail, error,
};
use typst_library::engine::{Engine, Sink, Traced};
use typst_library::foundations::{
    Arg, Args, Binding, BindingAccess, Capturer, Closure, ClosureNode, Content, Context,
    CustomElem, Func, NativeElement, Pattern, Repr, Scope, Scopes, SequenceElem,
    StyleChain, SymbolElem, Type, Value,
};
use typst_library::introspection::Introspector;
use typst_library::math::LrElem;
use typst_library::{Library, World};
use typst_syntax::ast::{self, AstNode};
use typst_syntax::{DiagSpan, Edition, LinkedNode, Span, Spanned, SyntaxNode};
use typst_utils::{LazyHash, Protected};

use crate::code::eval_chain_link;
use crate::{
    Eval, FlowEvent, Route, Vm, access_chain, call_method_mut, has_optional_access,
    hint_if_shadowed_std, is_dict_mutating_method, is_mutating_method,
};

impl Eval for ast::FuncCall<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        Ok(eval_call(vm, self)?.unwrap_or(Value::None))
    }
}

/// Evaluates a function call. Yields `None` if an optional access in its
/// chain short-circuits, in which case the arguments are not evaluated.
pub(crate) fn eval_call(vm: &mut Vm, call: ast::FuncCall) -> SourceResult<Option<Value>> {
    let span = call.span();
    let callee = call.callee();

    vm.engine.route.check_call_depth(span)?;

    // Try to evaluate as a call to an associated function or field.
    if let ast::Expr::FieldAccess(access) = callee {
        return eval_method_call(vm, call, access);
    }

    // Function call order: we evaluate the callee before the arguments.
    let Some(callee_value) = eval_chain_link(vm, callee)? else {
        return Ok(None);
    };
    let func = callee_value
        .cast::<Func>()
        .map_err(|err| hint_if_shadowed_std(vm, &callee, err))
        .at(callee.span())?;
    let args = call.args().eval(vm)?.spanned(span);
    call_func(vm, func, args, span).map(Some)
}

/// Evaluates a call whose callee is a field access. Kept apart from
/// [`eval_call`] so that the stack frame of plain calls, which recursion goes
/// through, stays small in debug builds.
fn eval_method_call(
    vm: &mut Vm,
    call: ast::FuncCall,
    access: ast::FieldAccess,
) -> SourceResult<Option<Value>> {
    let span = call.span();
    let callee = call.callee();
    let target_expr = access.target();
    let field = access.field();
    let (target, maybe_args) = if is_mutating_method(field.as_str()) {
        match maybe_resolve_mutating(vm, access, call.args(), span)? {
            Ok(value) => return Ok(value),
            Err((target, args)) => (target, Some(args)),
        }
    } else {
        match eval_chain_link(vm, target_expr)? {
            Some(Value::None) if access.optional() => return Ok(None),
            Some(target) => (target, None),
            None => return Ok(None),
        }
    };

    let value = match eval_field_callee(
        vm,
        access.to_untyped(),
        field.as_str(),
        field.span(),
        target,
        false,
    )? {
        FieldCallee::Func(func) => {
            let args = match maybe_args {
                Some(args) => args,
                None => call.args().eval(vm)?.spanned(span),
            };
            call_func(vm, func, args, span)
        }
        FieldCallee::Method(func, target) => {
            let mut args = match maybe_args {
                Some(args) => args,
                None => call.args().eval(vm)?.spanned(span),
            };
            // Method calls pass the target as the first argument.
            args.insert(0, target_expr.span(), target);
            call_func(vm, func, args, span)
        }
        FieldCallee::NonFunc(_, err) => Err(err).at(callee.span()),
    };
    value.map(Some)
}

impl Eval for ast::MathCall<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        eval_math_call(vm, self)
    }
}

/// Evaluate a function call in math.
fn eval_math_call(vm: &mut Vm, math_call: ast::MathCall) -> SourceResult<Value> {
    let span = math_call.span();
    let callee = math_call.callee();
    let mut target_span = Span::detached();

    vm.engine.route.check_call_depth(span)?;

    let math_call_result = match callee {
        ast::MathAccess::MathIdent(ident) => {
            let callee_value = ident.eval(vm)?;
            // We need to call `trace_at` for the callee manually because we did
            // not evaluate via `ast::Expr::eval()`.
            vm.trace_at(ident.span(), &callee_value);
            match callee_value.clone().cast::<Func>() {
                Ok(func) => FieldCallee::Func(func),
                Err(err) => FieldCallee::NonFunc(callee_value, err),
            }
        }
        ast::MathAccess::MathFieldAccess(access) => {
            let target_expr = access.target();
            target_span = target_expr.span();
            let field = access.field();
            let target = target_expr.eval(vm)?;
            if is_mutating_method(field.as_str())
                && matches!(target, Value::Array(_) | Value::Dict(_))
            {
                // FUTURE: This is probably worth allowing once we nail down
                // mutable method semantics.
                //
                // Mutable methods have always produced an error in math because
                // `Access` was never implemented for `MathIdent`, so this
                // explicit error is just nicer. And while we could start to
                // implement `Access`, making mutable methods work in math still
                // requires deeper changes because math mode needs to know
                // whether the target is actually a function before evaluating
                // arguments.
                bail!(
                    span,
                    "cannot call mutating methods in math";
                    hint: "try using code mode to call the method: `#{}`",
                        math_call.to_untyped().full_text();
                );
            }
            eval_field_callee(
                vm,
                access.to_untyped(),
                field.as_str(),
                field.span(),
                target,
                true,
            )?
        }
    };

    let math_args = math_call.args();
    match math_call_result {
        FieldCallee::Func(func) => {
            let args = math_args.eval(vm)?.spanned(span);
            call_func(vm, func.clone(), args, span)
                .map_err(|errors| hint_math_arg_errors(errors, &func, math_args))
        }
        FieldCallee::Method(func, target) => {
            let mut args = math_args.eval(vm)?.spanned(span);
            // Method calls pass the target as the first argument.
            args.insert(0, target_span, target);
            call_func(vm, func.clone(), args, span)
                .map_err(|errors| hint_math_arg_errors(errors, &func, math_args))
        }
        FieldCallee::NonFunc(callee_value, _) => {
            let parens = unparse_math_args(vm, math_args, callee)?;
            Ok(Value::Content(
                crate::math::display(vm, callee_value, callee.span()) + parens,
            ))
        }
    }
}

/// Adds hints to argument errors of a math function call that were likely
/// caused by a comma or colon meant to be displayed: `$abs(a, b)$` passes two
/// arguments and `$f(x: X -> Y)$` passes a named argument `x`.
fn hint_math_arg_errors(
    mut errors: EcoVec<SourceDiagnostic>,
    func: &Func,
    args: ast::MathArgs,
) -> EcoVec<SourceDiagnostic> {
    for error in errors.make_mut() {
        if error.message == "unexpected argument" {
            if is_after_comma(args, error.span) {
                error.hint("in math, commas separate the arguments of a function call");
                error.hint("to render the comma as text, escape it: `\\,`");
            }
        } else if error.message.starts_with("missing argument")
            || error.message.starts_with("unexpected argument: ")
        {
            for named in args.arg_items().filter_map(|item| match item.arg {
                ast::Arg::Named(named) => Some(named),
                _ => None,
            }) {
                let name = named.name().as_str();
                let text = named.to_untyped().full_text();
                // Values in code syntax (`size: #2em` or `delim: "["`) are
                // meant as named arguments.
                let value = text.split_once(':').map_or("", |(_, value)| value.trim());
                let unexpected =
                    error.message == eco_format!("unexpected argument: {name}");
                if !value.starts_with(['#', '"'])
                    && (unexpected || func.param(name).is_none())
                {
                    let fixed = text.replacen(":", "\\:", 1);
                    error.hint(eco_format!(
                        "in math, `{name}:` at the start of an argument is a named argument"
                    ));
                    error.hint(eco_format!(
                        "to render the colon as text, escape it: `{fixed}`"
                    ));
                }
            }
        }
    }
    errors
}

/// Whether the positional argument at the given span directly follows a comma.
fn is_after_comma(args: ast::MathArgs, span: DiagSpan) -> bool {
    let mut after_comma = false;
    for item in args.content_items() {
        match item {
            ast::MathArgItem::Space(_) => {}
            ast::MathArgItem::Comma(..) => after_comma = true,
            ast::MathArgItem::Arg(ast::Arg::Pos(expr))
                if DiagSpan::from(expr.span()) == span =>
            {
                return after_comma;
            }
            _ => after_comma = false,
        }
    }
    false
}

/// Call a function.
pub(crate) fn call_func(
    vm: &mut Vm,
    func: Func,
    args: Args,
    span: Span,
) -> SourceResult<Value> {
    let func = func.spanned(span);
    let f = || func.call(&mut vm.engine, vm.context, args, span);

    // Stacker is broken on WASM.
    #[cfg(target_arch = "wasm32")]
    return f();

    #[cfg(not(target_arch = "wasm32"))]
    stacker::maybe_grow(32 * 1024, 2 * 1024 * 1024, f)
}

/// Attempt to resolve a mutating method call by evaluating args and then
/// attempting to access the target mutably. If the target's type doesn't
/// support mutating methods (only Array/Dict actually do), returns the
/// evaluated value and arguments. Yields `Ok(None)` if an optional access in
/// the chain short-circuits.
///
/// This currently causes a number of bad errors due to limitations of the
/// [`Access`](crate::Access) trait used for mutation.
fn maybe_resolve_mutating(
    vm: &mut Vm,
    access: ast::FieldAccess,
    args: ast::Args,
    span: Span,
) -> SourceResult<Result<Option<Value>, (Value, Args)>> {
    let target = access.target();
    let field = access.field();
    let optional = access.optional();

    // In an optional chain, look at the target before evaluating the
    // arguments, which are skipped if the chain short-circuits.
    if (optional || has_optional_access(target))
        && access_chain(target, vm)?
            .is_none_or(|value| optional && matches!(value, Value::None))
    {
        return Ok(Ok(None));
    }

    // We evaluate the arguments first because `target_expr.access(vm)` mutably
    // borrows `vm`, so we won't be able to call `args.eval(vm)` afterwards.
    let args = args.eval(vm)?.spanned(span);
    let target = match access_chain(target, vm)? {
        Some(Value::None) if optional => return Ok(Ok(None)),
        Some(target) => target,
        None => return Ok(Ok(None)),
    };
    match target {
        // Skip methods that aren't actually mutating for dictionaries.
        target @ Value::Dict(_) if !is_dict_mutating_method(field.as_str()) => {
            Ok(Err((target.clone(), args)))
        }
        // Only arrays and dictionaries have mutable methods.
        target @ (Value::Array(_) | Value::Dict(_)) => {
            let value = call_method_mut(target, &field, args, span);
            let point = || Tracepoint::call(field.get().clone());
            Ok(Ok(Some(value.trace(vm.world(), point, span)?)))
        }
        target => Ok(Err((target.clone(), args))),
    }
}

/// The kind of callee in a field-access function call.
pub(crate) enum FieldCallee {
    /// A method on a type or on content, with the target value to be added as
    /// the first argument of the call.
    Method(Func, Value),
    /// A plain function to call.
    Func(Func),
    /// The field access doesn't actually produce a function. This will error in
    /// code, but not in math.
    NonFunc(Value, HintedString),
}

/// Evaluate a field-access callee, prioritizing associated functions of the
/// value's type, "methods", over fields on the specific value.
///
/// Calls to fields of a value are only allowed for functions (`assert.eq`),
/// types (`str.to-unicode`, `table.cell`), modules (`pdf.attach`), and symbols
/// (`arrow.l`).
///
/// In particular, calls to a field function are not allowed for dictionaries
/// because it would be ambiguous. If we did allow it, we would either have to
/// prioritize methods or field functions, but both choices are bad:
/// - Prioritizing methods would make all new method additions breaking changes.
/// - Prioritizing field functions would break methods for certain dictionaries,
///   e.g. `(at: x => ...).at(key)`.
pub(crate) fn eval_field_callee(
    vm: &mut Vm,
    access: &SyntaxNode,
    field: &str,
    field_span: Span,
    target: Value,
    in_math: bool,
) -> SourceResult<FieldCallee> {
    let guard = vm.engine.binding_guard(field_span);

    let mut is_method_call = false;
    let target_ty = target.ty();
    let content_ty = Type::of::<Content>();
    let callee_value = if let Some(method) = target_ty.scope().get(field) {
        is_method_call = true;
        let ty = target_ty.short_name();
        method
            .read(guard)
            .or_cannot(format_args!("call method `{field}` on {ty}"))
            .at(field_span)?
            .clone()
    } else if let Value::Content(content) = &target
        && let Some(method) = content
            .elem()
            .scope()
            .get(field)
            // Instances of custom types also have the methods of content.
            .or_else(|| content_ty.scope().get(field))
    {
        is_method_call = true;
        method
            .read(guard)
            .or_cannot(format_args!("call method `{field}` on content"))
            .at(field_span)?
            .clone()
    } else if let Value::Type(ty) = &target
        && ty.to_custom().is_some()
        && ty.scope().get(field).is_none()
        && let Some(method) = Type::of::<Func>().scope().get(field)
    {
        // A custom type is also its own constructor, so it has the methods of
        // functions, like `where`, unless its body defines them.
        is_method_call = true;
        method
            .read(guard)
            .or_cannot(format_args!("call method `{field}` on function"))
            .at(field_span)?
            .clone()
    } else if matches!(target, Value::Symbol(_) | Value::Type(_) | Value::Module(_)) {
        // These types are allowed to use field call syntax on non-methods.
        target.field(field, guard).at(field_span)?
    } else if let Value::Func(func) = &target {
        // Functions can also use field call syntax on non-methods, but not for
        // settable fields accessed from context.
        match target.field(field, guard).at(field_span) {
            Ok(callee_value) => callee_value,
            Err(err) => {
                if let Some(element) = func.to_element()
                    && let Some(field_accessor) = element.settable_field_accessor(field)
                {
                    let styles = vm.context.styles().at(field_span)?;
                    let callee_value = field_accessor(styles);
                    bail!(disallowed_field_call_error(
                        callee_value,
                        access,
                        field,
                        target,
                        in_math
                    ));
                } else {
                    return Err(err);
                }
            }
        }
    } else {
        // Otherwise we are not allowed to call the field and produce an error.
        match target.field(field, guard) {
            // The field does exist.
            Ok(callee_value) => {
                bail!(disallowed_field_call_error(
                    callee_value,
                    access,
                    field,
                    target,
                    in_math
                ));
            }
            // The field does not exist. We don't try as hard on the error here
            // to avoid assuming the user's intent.
            Err(_) => {
                let (kind, name) = element_or_type_with_name(&target);
                let on_elements = matches!(&target, Value::Array(array)
                if !array.is_empty()
                    && array.iter().all(|item| {
                        item.ty().scope().get(field).is_some()
                            || matches!(item, Value::Content(content)
                                if content.elem().scope().get(field).is_some()
                                    || content_ty.scope().get(field).is_some())
                    }));
                if on_elements {
                    bail!(
                        access.span(), "{kind} {name} has no method `{field}`";
                        hint: "call it on each element with `.map(.{field}())`";
                    );
                }
                bail!(access.span(), "{kind} {name} has no method `{field}`");
            }
        }
    };

    vm.trace_at(access.span(), &callee_value);

    match callee_value.clone().cast::<Func>() {
        Ok(func) if is_method_call => Ok(FieldCallee::Method(func, target)),
        Ok(func) => Ok(FieldCallee::Func(func)),
        Err(err) => Ok(FieldCallee::NonFunc(callee_value, err)),
    }
}

/// Produce an error for calls to fields that do exist, but are not allowed to
/// be called with field-access syntax.
///
/// The types that do allow direct field-access calling are `Symbol`, `Type`,
/// `Module`, and `Func`. Although functions don't allow settable fields
/// accessed from context (like `heading.numbering`) to be called directly.
///
/// The main types that allow field-access but disallow calling are `Dict`,
/// named `Args`, and `Content`.
///
/// And the remaining types/fields that could produce this error are:
/// - `Alignment`: `.x`, `.y`
/// - `Length`: `.abs`, `.em`
/// - `Rel`: `.ratio`, `.length`
/// - `Stroke`: `.cap`, `.dash`, `.join`, `.miter-limit`, `.paint`, `.thickness`
/// - `Version`: `.major`, `.minor`, `.patch`
fn disallowed_field_call_error(
    callee_value: Value,
    access: &SyntaxNode,
    field: &str,
    target: Value,
    in_math: bool,
) -> SourceDiagnostic {
    let is_dict = matches!(target, Value::Dict(_));
    let is_named = matches!(target, Value::Args(_));
    let mut err = if is_dict {
        // Dictionaries get a specific error & hint because they're the easiest
        // to attempt this with, and users need to be told directly why it's not
        // allowed.
        error!(access.span(), "cannot directly call dictionary keys as functions")
    } else if is_named {
        // Also give the custom error & hint for named arguments.
        error!(access.span(), "cannot directly call named argument fields as functions")
    } else {
        let (kind, name) = element_or_type_with_name(&target);
        error!(access.span(), "`{field}` is not a valid method for {kind} `{name}`")
    };

    if callee_value.clone().cast::<Func>().is_ok() {
        err.hint(eco_format!(
            "to call the stored function, {}wrap the field access \
                in parentheses: `{}({})(..)`",
            if in_math { "use code mode and " } else { "" },
            if in_math { "#" } else { "" },
            access.full_text(),
        ));
    } else if in_math {
        err.hint("try adding a space before the parentheses");
    } else {
        err.hint(eco_format!(
            "to access the `{field}` {}, remove the function arguments: `{}`",
            if is_dict {
                "key"
            } else if is_named {
                "argument"
            } else {
                "field"
            },
            access.full_text(),
        ));
    }

    if is_dict {
        err.hint(
            "dictionary keys cannot be used with method syntax as keys could conflict \
                with built-in method names",
        );
    } else if is_named {
        err.hint(
            "named arguments cannot be used with method syntax as argument names could \
                conflict with built-in method names",
        );
    }

    err
}

/// If the value is content, the string "element" and the name of its element
/// function, or the string "type" and the name of the value's type.
fn element_or_type_with_name(value: &Value) -> (&'static str, EcoString) {
    if let Value::Content(content) = value
        && !content.is::<CustomElem>()
    {
        ("element", content.elem().name().into())
    } else {
        ("type", value.ty().long_name().into())
    }
}

impl Eval for ast::Args<'_> {
    type Output = Args;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let mut items = EcoVec::with_capacity(self.items().count());

        for arg in self.items() {
            let span = arg.span();
            match arg {
                ast::Arg::Pos(expr) => {
                    items.push(Arg {
                        span,
                        name: None,
                        value: Spanned::new(expr.eval(vm)?, expr.span()),
                    });
                }
                ast::Arg::Named(named) => {
                    let expr = named.expr();
                    items.push(Arg {
                        span,
                        name: Some(named.name().get().clone().into()),
                        value: Spanned::new(expr.eval(vm)?, expr.span()),
                    });
                }
                ast::Arg::Spread(spread) => {
                    spread_into(&mut items, spread.expr().eval(vm)?, span)?;
                }
            }
        }

        // We do *not* use the `self.span()` here because we want the callsite
        // span to be one level higher (the whole function call).
        Ok(Args { span: Span::detached(), items })
    }
}

/// Adds the items of a spread value to arguments.
fn spread_into(items: &mut EcoVec<Arg>, value: Value, span: Span) -> SourceResult<()> {
    match value {
        Value::None => {}
        Value::Array(array) => {
            items.extend(array.into_iter().map(|value| Arg {
                span,
                name: None,
                value: Spanned::new(value, span),
            }));
        }
        Value::Dict(dict) => {
            items.extend(dict.into_iter().map(|(key, value)| Arg {
                span,
                name: Some(key),
                value: Spanned::new(value, span),
            }));
        }
        Value::Args(args) => items.extend(args.items),
        v => bail!(span, "cannot spread {}", v.ty()),
    }
    Ok(())
}

/// The value that the right-hand side of `is` tests against if it looks like
/// a constructor pattern but is a call, like `selector(heading)`. A
/// constructor pattern whose path names a type or enum variant with fields,
/// like `form.circle(r)`, destructures instead, for which this yields `None`.
pub(crate) fn is_call(vm: &mut Vm, pattern: ast::Pattern) -> SourceResult<Option<Value>> {
    let ast::Pattern::Constructor(constructor) = pattern else { return Ok(None) };
    if let Ok(Value::Type(ty)) = constructor.path().eval(vm)
        && ty.to_custom().is_some()
    {
        return Ok(None);
    }
    call_pattern(vm, constructor).map(Some)
}

/// Calls the path of a constructor pattern with the patterns in its
/// parentheses as arguments, which must be expressions.
fn call_pattern(vm: &mut Vm, pattern: ast::ConstructorPattern) -> SourceResult<Value> {
    let span = pattern.span();
    let path = pattern.path();
    vm.engine.route.check_call_depth(span)?;

    let ast::Expr::FieldAccess(access) = path else {
        let func = path.eval(vm)?.cast::<Func>().at(path.span())?;
        let args = pattern_args(vm, pattern.fields())?.spanned(span);
        return call_func(vm, func, args, span);
    };

    let target = access.target().eval(vm)?;
    let field = access.field();
    match eval_field_callee(
        vm,
        access.to_untyped(),
        field.as_str(),
        field.span(),
        target,
        false,
    )? {
        FieldCallee::Func(func) => {
            let args = pattern_args(vm, pattern.fields())?.spanned(span);
            call_func(vm, func, args, span)
        }
        FieldCallee::Method(func, target) => {
            let mut args = pattern_args(vm, pattern.fields())?.spanned(span);
            args.insert(0, access.target().span(), target);
            call_func(vm, func, args, span)
        }
        FieldCallee::NonFunc(_, err) => Err(err).at(path.span()),
    }
}

/// Evaluates the patterns in the parentheses of a constructor pattern as the
/// arguments of a call.
fn pattern_args(vm: &mut Vm, fields: ast::Destructuring) -> SourceResult<Args> {
    let mut items = EcoVec::new();
    for item in fields.items() {
        let span = item.span();
        match item {
            ast::DestructuringItem::Pattern(pattern) => items.push(Arg {
                span,
                name: None,
                value: Spanned::new(pattern_value(vm, pattern)?, pattern.span()),
            }),
            ast::DestructuringItem::Named(named) => {
                let pattern = named.pattern();
                items.push(Arg {
                    span,
                    name: Some(named.name().get().clone().into()),
                    value: Spanned::new(pattern_value(vm, pattern)?, pattern.span()),
                });
            }
            ast::DestructuringItem::Spread(spread) => match spread.sink_expr() {
                Some(expr) => spread_into(&mut items, expr.eval(vm)?, span)?,
                None => return Err(not_an_argument(span)),
            },
        }
    }
    Ok(Args { span: Span::detached(), items })
}

/// Evaluates a pattern in the parentheses of a constructor pattern as the
/// expression it reads as in a call.
fn pattern_value(vm: &mut Vm, pattern: ast::Pattern) -> SourceResult<Value> {
    match pattern {
        ast::Pattern::Normal(expr) => expr.eval(vm),
        ast::Pattern::Parenthesized(parenthesized) => {
            pattern_value(vm, parenthesized.pattern())
        }
        ast::Pattern::Constructor(constructor) => call_pattern(vm, constructor),
        _ => Err(not_an_argument(pattern.span())),
    }
}

/// The error for a pattern in the parentheses of a call after `is` that no
/// expression can be.
#[cold]
fn not_an_argument(span: Span) -> EcoVec<SourceDiagnostic> {
    ecow::eco_vec![error!(
        span, "this pattern cannot be an argument";
        hint: "parentheses after `is` only destructure if the path before them \
               is a type or an enum variant with fields";
        hint: "otherwise, the path is called with the expressions in the \
               parentheses"
    )]
}

impl Eval for ast::MathArgs<'_> {
    type Output = Args;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        // Math args need to fully separate named/pos to handle two-dimensional
        // args correctly, for example: `mat(a, delim:"[", b; c, d)`.
        let mut named = EcoVec::new();
        let mut pos = Vec::new();
        let mut two_dim_start: Option<usize> = None;

        /// Optimize two-dimensional args by using `pos` as the sole container
        /// while iterating and only group into an array when we encounter a
        /// semicolon.
        fn drain_into_array(pos: &mut Vec<Arg>, start: usize, span: Span) {
            let array = pos.drain(start..).map(|arg| arg.value.v).collect();
            pos.push(Arg {
                span,
                name: None,
                value: Spanned::new(Value::Array(array), span),
            });
        }

        for ast::MathArg { arg, ends_in_semicolon } in self.arg_items() {
            let span = arg.span();
            match arg {
                ast::Arg::Pos(expr) => {
                    pos.push(Arg {
                        span,
                        name: None,
                        value: Spanned::new(expr.eval(vm)?, expr.span()),
                    });
                }
                ast::Arg::Named(named_arg) => {
                    let expr = named_arg.expr();
                    named.push(Arg {
                        span,
                        name: Some(named_arg.name().get().clone().into()),
                        value: Spanned::new(expr.eval(vm)?, expr.span()),
                    });
                }
                ast::Arg::Spread(spread) => match spread.expr().eval(vm)? {
                    Value::None => {}
                    Value::Array(array) => {
                        pos.extend(array.into_iter().map(|value| Arg {
                            span,
                            name: None,
                            value: Spanned::new(value, span),
                        }));
                    }
                    Value::Dict(dict) => {
                        named.extend(dict.into_iter().map(|(key, value)| Arg {
                            span,
                            name: Some(key),
                            value: Spanned::new(value, span),
                        }));
                    }
                    Value::Args(args) => {
                        for arg in args.items {
                            if arg.name.is_none() {
                                pos.push(arg);
                            } else {
                                named.push(arg);
                            }
                        }
                    }
                    v => bail!(spread.span(), "cannot spread {}", v.ty()),
                },
            }
            if ends_in_semicolon {
                let start = two_dim_start.unwrap_or(0);
                // There's not really a better span to use :/
                drain_into_array(&mut pos, start, self.span());
                two_dim_start = Some(pos.len());
            }
        }

        if let Some(start) = two_dim_start
            && start != pos.len()
        {
            drain_into_array(&mut pos, start, self.span());
        }

        named.extend(pos);
        Ok(Args { span: Span::detached(), items: named })
    }
}

/// For non-functions in math, we evaluate the arguments and punctuation as
/// content and wrap in an [`LrElem`].
fn unparse_math_args(
    vm: &mut Vm,
    args: ast::MathArgs,
    callee: ast::MathAccess,
) -> SourceResult<Content> {
    let mut body = Vec::new();
    let mut errors = EcoVec::new();
    for item in args.content_items() {
        match item {
            ast::MathArgItem::Space(space) => {
                body.push(space.eval(vm)?.spanned(space.span()));
            }
            ast::MathArgItem::Comma(c, node)
            | ast::MathArgItem::Semicolon(c, node)
            | ast::MathArgItem::LeftParen(c, node)
            | ast::MathArgItem::RightParen(c, node) => {
                body.push(SymbolElem::packed(c).spanned(node.span()));
            }
            ast::MathArgItem::Arg(ast::Arg::Pos(expr)) => {
                // We use `Value::display` to convert argument expressions into
                // content instead of `Content::from_value`. This makes it so we
                // don't error on `$sin(#1)$` because we don't error on `$#1$`.
                body.push(expr.eval(vm)?.display().spanned(expr.span()));
            }
            ast::MathArgItem::Arg(ast::Arg::Named(named)) => {
                let name = callee.to_untyped().full_text();
                let fixed = named.to_untyped().full_text().replacen(":", "\\:", 1);
                errors.push(error!(
                    named.span(), "named-argument syntax can only be used with functions";
                    hint[callee.span()]: "`{name}` is not a function";
                    hint: "to render the colon as text, escape it: `{fixed}`";
                ));
            }
            ast::MathArgItem::Arg(ast::Arg::Spread(spread)) => {
                let name = callee.to_untyped().full_text();
                let fixed = spread.to_untyped().full_text().replacen("..", ".. ", 1);
                errors.push(error!(
                    spread.span(), "spread-argument syntax can only be used with functions";
                    hint[callee.span()]: "`{name}` is not a function";
                    hint: "to render the dots as text, add a space: `{fixed}`";
                ));
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(LrElem::new(SequenceElem::new(body).pack())
        .pack()
        .spanned(args.span()))
}

impl Eval for ast::Closure<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        // Evaluate type hints and default values of named parameters, and
        // check the defaults against their hints.
        let mut defaults = Vec::new();
        let mut hints = Vec::new();
        for (i, param) in self.params().children().enumerate() {
            if let Some(expr) = param.hint() {
                let pattern = Pattern::new(expr.eval(vm)?).at(expr.span())?;
                hints.resize(i, None);
                hints.push(Some(pattern));
            }

            if let ast::Param::Named(named) = param {
                let expr = named.expr();
                let mut default = expr.eval(vm)?;
                if let Some(Some(hint)) = hints.get(i) {
                    default =
                        hint.cast(default, vm.context.styles().ok()).at(expr.span())?;
                }
                defaults.push(default);
            }
        }

        let returns = match self.return_type() {
            Some(ty) => {
                let expr = ty.expr();
                Some(Pattern::new(expr.eval(vm)?).at(expr.span())?)
            }
            None => None,
        };

        // Collect captured variables.
        let captured = {
            let mut visitor = CapturesVisitor::new(Some(&vm.scopes), Capturer::Function);
            visitor.visit(self.to_untyped());
            visitor.finish()
        };

        // Define the closure.
        let closure = Closure {
            node: ClosureNode::Closure(self.to_untyped().clone()),
            defaults,
            hints,
            returns,
            captured,
            num_pos_params: self
                .params()
                .children()
                .filter(|p| match p {
                    ast::Param::Pos(ast::Pattern::Typed(typed)) => !typed.named(),
                    p => matches!(p, ast::Param::Pos(_)),
                })
                .count(),
            edition: vm.edition,
            params_span: self.params().span(),
            group: None,
        };

        Ok(Value::Func(Func::from(closure).spanned(self.span())))
    }
}

/// Call the function in the context with the arguments.
#[comemo::memoize]
#[expect(clippy::too_many_arguments)]
pub fn eval_closure(
    func: &Func,
    closure: &LazyHash<Closure>,
    world: Tracked<dyn World + '_>,
    library: &LazyHash<Library>,
    introspector: Tracked<dyn Introspector + '_>,
    traced: Tracked<Traced>,
    sink: TrackedMut<Sink>,
    route: Tracked<Route>,
    context: Tracked<Context>,
    mut args: Args,
) -> SourceResult<Value> {
    let (name, params, body) = match closure.node {
        ClosureNode::Closure(ref node) => {
            let closure =
                node.cast::<ast::Closure>().expect("node to be an `ast::Closure`");
            (closure.name(), closure.params(), closure.body())
        }
        ClosureNode::Context(ref node) | ClosureNode::Accessor(ref node) => {
            (None, ast::Params::placeholder(), node.cast().unwrap())
        }
    };

    // Don't leak the scopes from the call site. Instead, we use the scope
    // of captured variables we collected earlier.
    let mut scopes = Scopes::new(None);
    scopes.top = closure.captured.clone();

    // Prepare the engine.
    let introspector = Protected::from_raw(introspector);
    let engine = Engine {
        library,
        world,
        introspector,
        traced,
        sink,
        route: Route::extend(route),
    };

    // Prepare VM.
    let mut vm = Vm::new(engine, context, scopes, body.span(), closure.edition);
    vm.in_function = true;

    if let ast::Expr::Accessor(accessor) = body {
        let value = args.expect::<Value>("it")?;
        args.finish()?;
        return crate::code::apply_accessor(&mut vm, accessor, value);
    }

    // Provide the closure itself for recursive calls.
    if let Some(name) = name {
        vm.define(name, func.clone());
    }

    // Provide the other functions of its group that it calls.
    if let Some((group, index)) = &closure.group {
        for (name, member) in group.links(*index) {
            vm.define(name, member);
        }
    }

    // A positional parameter can also be passed by name, and one typed as
    // `T?` can be left out. Positional arguments go to the parameters that are
    // not passed by name, in order. The optional ones come last, so they get
    // what is left.
    let bindings = pos_bindings(closure, params, &args);
    let slots = bindings
        .iter()
        .filter(|b| matches!(b, PosBinding::Required | PosBinding::Optional))
        .count();
    let num_pos_args = args.to_pos().len();
    let sink_size = num_pos_args.checked_sub(slots);
    let mut bindings = bindings.into_iter();
    let mut by_name = None;

    let styles = context.styles().ok();
    let mut sink = None;
    let mut sink_pos_values = None;
    let mut defaults = closure.defaults.iter();
    let mut hints = closure.hints.iter();
    for p in params.children() {
        let hint = hints.next().and_then(Option::as_ref);
        match p {
            ast::Param::Pos(mut pattern) => {
                if let ast::Pattern::Typed(typed) = pattern {
                    pattern = typed.pattern();
                }
                let binding = bindings.next().unwrap();
                match pattern {
                    ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
                        let value = match binding {
                            PosBinding::Named => {
                                by_name.get_or_insert(ident);
                                named_hinted(&mut args, &ident, hint, styles, p)?
                                    .unwrap_or_default()
                            }
                            PosBinding::Keyword { optional } => {
                                match named_hinted(&mut args, &ident, hint, styles, p)? {
                                    Some(value) => value,
                                    None if optional => Value::None,
                                    None => return Err(missing_named(&args, &ident)),
                                }
                            }
                            PosBinding::Optional if !has_positional(&args) => Value::None,
                            PosBinding::Optional => {
                                expect_hinted(&mut args, &ident, hint, styles, p)?
                            }
                            PosBinding::Required => {
                                expect_hinted(&mut args, &ident, hint, styles, p)?
                            }
                        };
                        vm.define(ident, value);
                    }
                    pattern => {
                        let value = expect_hinted(
                            &mut args,
                            "pattern parameter",
                            hint,
                            styles,
                            p,
                        )?;
                        crate::destructure(&mut vm, pattern, value)?;
                    }
                }
            }
            ast::Param::Spread(spread) => {
                sink = Some((spread.sink_ident(), hint));
                if let Some(sink_size) = sink_size {
                    sink_pos_values = Some(args.consume(sink_size)?);
                }
            }
            ast::Param::Named(named) => {
                let name = named.name();
                let default = defaults.next().unwrap();
                let value = named_hinted(&mut args, &name, hint, styles, p)?;
                vm.define(name, value.unwrap_or_else(|| default.clone()));
            }
        }
    }

    if let Some((sink, hint)) = sink {
        // Remaining args are captured regardless of whether the sink is named.
        let mut remaining_args = args.take();
        if let Some(sink_name) = sink {
            if let Some(sink_pos_values) = sink_pos_values {
                remaining_args.items.extend(sink_pos_values);
            }
            if let Some(hint) = hint {
                for arg in remaining_args.items.make_mut() {
                    let value = std::mem::take(&mut arg.value.v);
                    arg.value.v = hint.cast(value, styles).at(arg.value.span)?;
                }
            }
            vm.define(sink_name, remaining_args);
        }
    }

    // Ensure all arguments have been used.
    if let Some(name) = by_name
        && let Some(arg) = args.items.iter().find(|arg| arg.name.is_none())
    {
        return Err(passed_twice(arg.span, &name));
    }
    args.finish()?;

    // Handle control flow.
    let output = body.eval(&mut vm)?;
    let (output, returned) = match vm.flow {
        Some(FlowEvent::Return(span, explicit, _)) => {
            (explicit.unwrap_or(output), Some(span))
        }
        Some(flow) => bail!(flow.forbidden()),
        None => (output, None),
    };

    match &closure.returns {
        Some(returns) => cast_return(closure, returns, output, styles, returned),
        None => Ok(output),
    }
}

/// Casts a function's result through its declared return type. `returned` is
/// the span of the `return` that ended the call, if any.
#[inline(never)]
fn cast_return(
    closure: &Closure,
    returns: &Pattern,
    value: Value,
    styles: Option<StyleChain>,
    returned: Option<Span>,
) -> SourceResult<Value> {
    returns
        .cast(value, styles)
        .map_err(|error| return_error(closure, error, returned))
}

/// The error for a returned value that doesn't fit the declared return type.
/// It points at the returned expression, or at the body for the value it
/// evaluates to.
#[cold]
fn return_error(
    closure: &Closure,
    mut error: HintedString,
    returned: Option<Span>,
) -> EcoVec<SourceDiagnostic> {
    let ClosureNode::Closure(node) = &closure.node else { unreachable!() };
    let closure = node.cast::<ast::Closure>().expect("node to be an `ast::Closure`");
    let body = closure.body();
    let span = match returned {
        Some(span) => LinkedNode::new(body.to_untyped())
            .find(span)
            .and_then(|node| Some(node.cast::<ast::FuncReturn>()?.body()?.span()))
            .unwrap_or(span),
        None => body.span(),
    };

    if let Some(ty) = closure.return_type() {
        let ty = ty.expr().to_untyped().full_text();
        error.hint(match closure.name() {
            Some(name) => eco_format!("`{}` is declared to return `{ty}`", name.as_str()),
            None => eco_format!("the function is declared to return `{ty}`"),
        });
    }

    Err::<(), _>(error).at(span).unwrap_err()
}

/// How a parameter of a closure that is not declared with a default gets its
/// value in a call.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum PosBinding {
    /// From the next positional argument.
    Required,
    /// From the next positional argument if there is one, and otherwise
    /// `none`. Parameters typed as `T?` are optional.
    Optional,
    /// From the named argument with the parameter's name.
    Named,
    /// Only from the named argument with the parameter's name, as for a typed
    /// parameter without `_` before its name. If there is none, the value is
    /// `none` for an optional parameter and an error otherwise.
    Keyword { optional: bool },
}

/// How each parameter of the closure without a default, other than the sink,
/// gets its value from the arguments, in parameter order.
fn pos_bindings(closure: &Closure, params: ast::Params, args: &Args) -> Vec<PosBinding> {
    params
        .children()
        .filter_map(|param| {
            let ast::Param::Pos(pattern) = param else { return None };
            let (pattern, optional) = match pattern {
                ast::Pattern::Typed(typed) if typed.named() => {
                    return Some(PosBinding::Keyword { optional: typed.optional() });
                }
                ast::Pattern::Typed(typed) => (typed.pattern(), typed.optional()),
                pattern => (pattern, false),
            };
            let ast::Pattern::Normal(ast::Expr::Ident(ident)) = pattern else {
                return Some(PosBinding::Required);
            };
            Some(if closure.edition == Edition::Fork && is_named(args, &ident) {
                PosBinding::Named
            } else if optional {
                PosBinding::Optional
            } else {
                PosBinding::Required
            })
        })
        .collect()
}

/// The error for a positional argument left over after its parameter was
/// passed by name.
#[cold]
#[inline(never)]
fn passed_twice(span: Span, name: &str) -> EcoVec<SourceDiagnostic> {
    eco_vec![
        error!(span, "unexpected argument"; hint: "`{name}` is already passed by name")
    ]
}

/// The error for a named parameter without a default that a call doesn't pass.
#[cold]
#[inline(never)]
fn missing_named(args: &Args, name: &str) -> EcoVec<SourceDiagnostic> {
    eco_vec![error!(
        args.span,
        "missing argument: {name}";
        hint: "pass it by name, as in `{name}: ..`"
    )]
}

/// Whether the arguments contain a positional argument.
fn has_positional(args: &Args) -> bool {
    args.items.iter().any(|arg| arg.name.is_none())
}

/// Whether the arguments contain a named argument with the given name.
fn is_named(args: &Args, name: &str) -> bool {
    args.items.iter().any(|arg| arg.name.as_deref() == Some(name))
}

/// Takes the named argument with the given name, cast through the parameter's
/// type hint.
fn named_hinted(
    args: &mut Args,
    name: &str,
    hint: Option<&Pattern>,
    styles: Option<StyleChain>,
    param: ast::Param,
) -> SourceResult<Option<Value>> {
    let Some(hint) = hint else { return args.named(name) };
    args.named::<Spanned<Value>>(name)?
        .map(|arg| {
            let found = matches!(hint, Pattern::Value(_)).then(|| arg.v.ty());
            hint.cast(arg.v, styles)
                .at(arg.span)
                .map_err(|errors| hint_value_as_type(errors, name, hint, found, param))
        })
        .transpose()
}

/// Takes the next positional argument, cast through the parameter's type hint.
fn expect_hinted(
    args: &mut Args,
    what: &str,
    hint: Option<&Pattern>,
    styles: Option<StyleChain>,
    param: ast::Param,
) -> SourceResult<Value> {
    let Some(hint) = hint else { return args.expect(what) };
    let arg = args.expect::<Spanned<Value>>(what)?;
    let found = matches!(hint, Pattern::Value(_)).then(|| arg.v.ty());
    hint.cast(arg.v, styles)
        .at(arg.span)
        .map_err(|errors| hint_value_as_type(errors, what, hint, found, param))
}

/// Explains a rejected argument of a parameter whose declared type is a plain
/// value like `none`. In the fork edition, `logo: none` declares the type
/// `none` and does not give a default as in the `typst` edition.
#[cold]
#[inline(never)]
fn hint_value_as_type(
    mut errors: EcoVec<SourceDiagnostic>,
    name: &str,
    hint: &Pattern,
    found: Option<Type>,
    param: ast::Param,
) -> EcoVec<SourceDiagnostic> {
    let (Pattern::Value(value), Some(found)) = (hint, found) else { return errors };
    let Some(expr) = param.hint() else { return errors };
    let value_ty = value.ty();
    let lit = value.repr();
    let ty = if matches!(value, Value::None) { "none" } else { value_ty.short_name() };
    let declared = if found == value_ty {
        eco_format!("{name}: {ty} = {lit}")
    } else {
        eco_format!("{name}: {} | {ty} = {lit}", found.short_name())
    };
    for error in errors.make_mut() {
        error.spanned_hint(
            eco_format!(
                "`{lit}` is declared as the type of `{name}` here, it is not a default"
            ),
            expr.span(),
        );
        error.hint(eco_format!("to give `{name}` a default, write `{name} = {lit}`"));
        error.hint(eco_format!(
            "to also accept other values, declare the type: `{declared}`"
        ));
    }
    errors
}

/// A visitor that determines which variables to capture for a closure.
pub struct CapturesVisitor<'a> {
    external: Option<&'a Scopes<'a>>,
    internal: Scopes<'a>,
    captures: Scope,
    capturer: Capturer,
}

impl<'a> CapturesVisitor<'a> {
    /// Create a new visitor for the given external scopes.
    pub fn new(external: Option<&'a Scopes<'a>>, capturer: Capturer) -> Self {
        Self {
            external,
            internal: Scopes::new(None),
            captures: Scope::new(),
            capturer,
        }
    }

    /// Return the scope of captured variables.
    pub fn finish(self) -> Scope {
        self.captures
    }

    /// Visit any node and collect all captured variables.
    pub fn visit(&mut self, node: &SyntaxNode) {
        match node.cast() {
            // Every identifier is a potential variable that we need to capture.
            // Identifiers that shouldn't count as captures because they
            // actually bind a new name are handled below (individually through
            // the expressions that contain them).
            Some(ast::Expr::Ident(ident)) => {
                self.capture(ident.get(), Scopes::get_binding);
            }
            Some(ast::Expr::MathIdent(ident)) => {
                self.capture(ident.get(), Scopes::get_binding_in_math);
            }

            // Code and content blocks create a scope.
            Some(ast::Expr::CodeBlock(_) | ast::Expr::ContentBlock(_)) => {
                self.internal.enter();
                for child in node.children() {
                    self.visit(child);
                }
                self.internal.exit();
            }

            // Only the arguments of an accessor's method calls can capture.
            Some(ast::Expr::Accessor(accessor)) => {
                for (_, _, args) in accessor.segments() {
                    if let Some(args) = args {
                        self.visit(args.to_untyped());
                    }
                }
            }

            // Don't capture the field of a field access.
            Some(ast::Expr::FieldAccess(access)) => {
                self.visit(access.target().to_untyped());
            }
            Some(ast::Expr::MathFieldAccess(access)) => {
                self.visit(access.target().to_untyped());
            }

            // A closure contains parameter bindings, which are bound before the
            // body is evaluated. Care must be taken so that the default values
            // of named parameters cannot access previous parameter bindings.
            Some(ast::Expr::Closure(expr)) => {
                for param in expr.params().children() {
                    if let Some(hint) = param.hint() {
                        self.visit(hint.to_untyped());
                    }
                    if let ast::Param::Named(named) = param {
                        self.visit(named.expr().to_untyped());
                    }
                }
                if let Some(ty) = expr.return_type() {
                    self.visit(ty.expr().to_untyped());
                }

                self.internal.enter();
                if let Some(name) = expr.name() {
                    self.bind(name);
                }

                for param in expr.params().children() {
                    match param {
                        ast::Param::Pos(pattern) => {
                            for ident in pattern.bindings() {
                                self.bind(ident);
                            }
                        }
                        ast::Param::Named(named) => self.bind(named.name()),
                        ast::Param::Spread(spread) => {
                            if let Some(ident) = spread.sink_ident() {
                                self.bind(ident);
                            }
                        }
                    }
                }

                self.visit(expr.body().to_untyped());
                self.internal.exit();
            }

            // The fields of a type are not variables. The type's body sees the
            // type under its name.
            Some(ast::Expr::TypeDef(def)) => {
                self.visit_fields(def.params());
                self.bind(def.name());
                if let Some(body) = def.body() {
                    self.visit(body.to_untyped());
                }
            }

            // The same holds for the fields of an enum's variants and its body.
            Some(ast::Expr::EnumDef(def)) => {
                for params in def.variants().children().filter_map(|v| v.params()) {
                    self.visit_fields(params);
                }
                self.bind(def.name());
                if let Some(body) = def.body() {
                    self.visit(body.to_untyped());
                }
            }

            // A let expression contains a binding, but that binding is only
            // active after the body is evaluated.
            Some(ast::Expr::LetBinding(expr)) => {
                if let Some(init) = expr.init() {
                    self.visit(init.to_untyped());
                }

                if let ast::LetBindingKind::Normal(pattern) = expr.kind() {
                    self.visit_pattern_exprs(pattern);
                }

                for ident in expr.kind().bindings() {
                    self.bind(ident);
                }
            }

            // A for loop contains one or two bindings in its pattern. These are
            // active after the iterable is evaluated but before the body is
            // evaluated.
            Some(ast::Expr::ForLoop(expr)) => {
                self.visit(expr.iterable().to_untyped());
                self.internal.enter();

                let pattern = expr.pattern();
                for ident in pattern.bindings() {
                    self.bind(ident);
                }

                self.visit(expr.body().to_untyped());
                self.internal.exit();
            }

            // An `is` with a pattern binds names in the condition of an `if`
            // or `while`. These are active in later operands of `and` and in
            // the body that runs when the condition holds.
            Some(ast::Expr::Conditional(expr)) => {
                if let Some(unwrap) = expr.unwrap() {
                    // The value is read before the name is bound, so that
                    // `if let x { .. }` reads the outer `x`.
                    self.visit(unwrap.value().to_untyped());
                    self.internal.enter();
                    self.bind(unwrap.binding());
                    self.visit(expr.if_body().to_untyped());
                    self.internal.exit();
                } else {
                    self.visit_condition(expr.condition(), expr.if_body());
                }
                if let Some(else_body) = expr.else_body() {
                    self.visit(else_body.to_untyped());
                }
            }
            Some(ast::Expr::WhileLoop(expr)) => {
                self.visit_condition(expr.condition(), expr.body());
            }

            // Elsewhere, the pattern of an `is` binds nothing.
            Some(ast::Expr::Binary(expr)) if let Some(pattern) = expr.pattern() => {
                self.visit(expr.lhs().to_untyped());
                self.visit_is_pattern(pattern);
            }

            // Each match arm binds the names in its pattern. These are active in
            // the arm's guard and body.
            Some(ast::Expr::Match(expr)) => {
                if let Some(scrutinee) = expr.scrutinee() {
                    self.visit(scrutinee.to_untyped());
                }
                for arm in expr.arms() {
                    if expr.scrutinee().is_none() {
                        if let Some(condition) = arm.condition() {
                            self.visit(condition.to_untyped());
                        }
                        self.visit(arm.body().to_untyped());
                        continue;
                    }
                    self.visit_pattern_exprs(arm.pattern());
                    self.internal.enter();
                    for ident in arm.pattern().bindings() {
                        self.bind(ident);
                    }
                    if let Some(guard) = arm.guard() {
                        self.visit(guard.to_untyped());
                    }
                    self.visit(arm.body().to_untyped());
                    self.internal.exit();
                }
            }

            // A try-catch expression binds the caught error in the catch block.
            Some(ast::Expr::Try(expr)) => {
                self.visit(expr.body().to_untyped());
                self.internal.enter();
                if let Some(name) = expr.binding() {
                    self.bind(name);
                }
                self.visit(expr.catch_body().to_untyped());
                self.internal.exit();
            }

            // An import contains items, but these are active only after the
            // path is evaluated.
            Some(ast::Expr::ModuleImport(expr)) => {
                self.visit(expr.source().to_untyped());
                if let Some(ast::Imports::Items(items)) = expr.imports() {
                    for item in items.iter() {
                        self.bind(item.bound_name());
                    }
                }
            }

            _ => {
                // Never capture the name part of a named pair.
                if let Some(named) = node.cast::<ast::Named>() {
                    self.visit(named.expr().to_untyped());
                    return;
                }

                // Everything else is traversed from left to right.
                for child in node.children() {
                    self.visit(child);
                }
            }
        }
    }

    /// Visit the condition of an `if` or `while` and the body that sees the
    /// condition's bindings.
    fn visit_condition(&mut self, condition: ast::Expr, body: ast::Expr) {
        self.internal.enter();
        self.visit_bound(condition);
        self.visit(body.to_untyped());
        self.internal.exit();
    }

    /// Visit a condition, binding the names of its patterns after `is` for the
    /// operands of `and` that follow them.
    fn visit_bound(&mut self, condition: ast::Expr) {
        if let ast::Expr::Binary(binary) = condition {
            match binary.op() {
                ast::BinOp::And => {
                    self.visit_bound(binary.lhs());
                    self.visit_bound(binary.rhs());
                    return;
                }
                ast::BinOp::Is if let Some(pattern) = binary.pattern() => {
                    self.visit(binary.lhs().to_untyped());
                    self.visit_is_pattern(pattern);
                    for ident in pattern.bindings() {
                        self.bind(ident);
                    }
                    return;
                }
                _ => {}
            }
        }
        self.visit(condition.to_untyped());
    }

    /// Visit the hints and defaults of the fields of a type or enum variant.
    fn visit_fields(&mut self, params: ast::Params) {
        for param in params.children() {
            if let Some(hint) = param.hint() {
                self.visit(hint.to_untyped());
            }
            if let ast::Param::Named(named) = param {
                self.visit(named.expr().to_untyped());
            }
        }
    }

    /// Visit the pattern after `is`, whose names might also be arguments.
    fn visit_is_pattern(&mut self, pattern: ast::Pattern) {
        self.visit_pattern_exprs(pattern);
        // A constructor pattern whose path is no type is a call with the
        // names in its parentheses as arguments.
        if let ast::Pattern::Constructor(constructor) = pattern {
            for ident in constructor.fields().bindings() {
                self.visit(ident.to_untyped());
            }
        }
    }

    /// Visit the type hints and paths in a pattern, which are evaluated before
    /// its bindings are defined.
    fn visit_pattern_exprs(&mut self, pattern: ast::Pattern) {
        match pattern {
            ast::Pattern::Typed(typed) => {
                self.visit(typed.hint().to_untyped());
                self.visit_pattern_exprs(typed.pattern());
            }
            ast::Pattern::Parenthesized(parenthesized) => {
                self.visit_pattern_exprs(parenthesized.pattern());
            }
            ast::Pattern::Destructuring(destructuring) => {
                for item in destructuring.items() {
                    match item {
                        ast::DestructuringItem::Pattern(pattern) => {
                            self.visit_pattern_exprs(pattern);
                        }
                        ast::DestructuringItem::Named(named) => {
                            self.visit_pattern_exprs(named.pattern());
                        }
                        ast::DestructuringItem::Spread(_) => {}
                    }
                }
            }
            ast::Pattern::Or(or) => {
                for alternative in or.alternatives() {
                    self.visit_pattern_exprs(alternative);
                }
            }
            ast::Pattern::Constructor(constructor) => {
                self.visit(constructor.path().to_untyped());
                self.visit_pattern_exprs(ast::Pattern::Destructuring(
                    constructor.fields(),
                ));
            }
            ast::Pattern::Normal(ast::Expr::FieldAccess(access)) => {
                self.visit(access.to_untyped());
            }
            ast::Pattern::Range(range) => {
                self.visit(range.start().to_untyped());
                self.visit(range.end().to_untyped());
            }
            ast::Pattern::Normal(_) | ast::Pattern::Placeholder(_) => {}
        }
    }

    /// Bind a new internal variable.
    fn bind(&mut self, ident: ast::Ident) {
        // The concrete value does not matter as we only use the scoping
        // mechanism of `Scopes`, not the values themselves.
        self.internal
            .top
            .bind(ident.get().clone(), Binding::detached(Value::None));
    }

    /// Capture a variable if it isn't internal.
    fn capture(
        &mut self,
        ident: &EcoString,
        getter: impl FnOnce(&'a Scopes<'a>, &str) -> HintedStrResult<&'a Binding>,
    ) {
        if self.internal.get_binding(ident).is_ok() {
            return;
        }

        // If the variable has already been captured, there is no need to look
        // it up again, since the external scopes don't change.
        if self.captures.get(ident).is_some() {
            return;
        }

        let binding = match self.external {
            Some(external) => match getter(external, ident) {
                Ok(binding) => binding.capture(self.capturer),
                Err(_) => return,
            },
            // The external scopes are only `None` when we are doing IDE capture
            // analysis, in which case the concrete value doesn't matter.
            None => Binding::detached(Value::None),
        };

        self.captures.bind(ident.clone(), binding);
    }
}

#[cfg(test)]
mod tests {
    use typst_syntax::parse;

    use super::*;

    #[track_caller]
    fn test(scopes: &Scopes, text: &str, result: &[&str]) {
        let mut visitor = CapturesVisitor::new(Some(scopes), Capturer::Function);
        let root = parse(text);
        visitor.visit(&root);

        let captures = visitor.finish();
        let mut names: Vec<_> = captures.iter().map(|(k, ..)| k).collect();
        names.sort();

        assert_eq!(names, result);
    }

    #[test]
    fn test_captures() {
        let mut scopes = Scopes::new(None);
        scopes.top.define("f", 0);
        scopes.top.define("x", 0);
        scopes.top.define("y", 0);
        scopes.top.define("z", 0);
        let s = &scopes;

        // Let binding and function definition.
        test(s, "#let x = x", &["x"]);
        test(s, "#let x; #(x + y)", &["y"]);
        test(s, "#let f(x, y) = x + y", &[]);
        test(s, "#let f(x, y) = f", &[]);
        test(s, "#let f = (x, y) => f", &["f"]);

        // Closure with different kinds of params.
        test(s, "#((x, y) => x + z)", &["z"]);
        test(s, "#((x = y, z) => x + z)", &["y"]);
        test(s, "#((..x) => x + y)", &["y"]);
        test(s, "#((x, y = x + z) => x + y)", &["x", "z"]);
        test(s, "#{x => x; x}", &["x"]);

        // Type hints are evaluated before the bindings exist.
        test(s, "#let f(x: y) = x", &["y"]);
        test(s, "#let f(x: x) = x", &["x"]);
        test(s, "#((x: y, z: z = f, ..w: x) => w)", &["f", "x", "y", "z"]);
        test(s, "#let x: y = z", &["y", "z"]);
        test(s, "#let x: x = 1", &["x"]);

        // In the typst edition, a named parameter's default follows a colon.
        test(s, "// @edition typst\n#((x: y, z) => x + z)", &["y"]);

        // So is a return type, before the function's own name is bound.
        test(s, "#let g(x) -> y = x", &["y"]);
        test(s, "#let g(x) -> x = x", &["x"]);
        test(s, "#let f(x) -> f | z? = f(x)", &["f", "z"]);

        // Show rule.
        test(s, "#show y: x => x", &["y"]);
        test(s, "#show y: x => x + z", &["y", "z"]);
        test(s, "#show x: x => x", &["x"]);

        // For loop.
        test(s, "#for x in y { x + z }", &["y", "z"]);
        test(s, "#for (x, y) in y { x + y }", &["y"]);
        test(s, "#for x in y {} #x", &["x", "y"]);

        // Match.
        test(s, "#match x { y => y + z }", &["x", "z"]);
        test(s, "#match x { (y, ..z) if y > z.len() => f(y, z) }", &["f", "x"]);
        test(s, "#match x { (1, y) | (y, 2) => y, _ => y }", &["x", "y"]);
        test(s, "#match x { y => 1 } #y", &["x", "y"]);
        test(s, "#match x { y is z => y }", &["x", "z"]);
        test(s, "#match x { (y is y, z) => z }", &["x", "y"]);

        // Try and catch.
        test(s, "#try { x } catch { y }", &["x", "y"]);
        test(s, "#try { x } catch z { z + y }", &["x", "y"]);
        test(s, "#try { z } catch z [#z]", &["z"]);
        test(s, "#try { x } catch z { } #z", &["x", "z"]);

        // Patterns after `is`.
        test(s, "#if x is (y,) { y + z }", &["x", "z"]);
        test(s, "#if (x,) is (x,) { x }", &["x"]);
        test(s, "#if x is (y, ..z) { f(y, z) } else { y }", &["f", "x", "y"]);
        test(s, "#if x is (y is z,) { y }", &["x", "z"]);
        test(s, "#if x is (y,) {} #y", &["x", "y"]);
        test(s, "#if x is (y,) and y > z { y }", &["x", "z"]);
        test(s, "#if y > 0 and x is (y,) { y }", &["x", "y"]);
        test(s, "#if x is y.z { y }", &["x", "y"]);
        test(s, "#if x is y.z(w) { w }", &["x", "y"]);
        test(s, "#if x { y } else { z }", &["x", "y", "z"]);
        test(s, "#while x is (y, ..z) { x = z; f(y) }", &["f", "x"]);
        test(s, "#while x is (y,) {} #y", &["x", "y"]);
        test(s, "#(x is (_, y.z))", &["x", "y"]);

        // Import.
        test(s, "#import z: x, y", &["z"]);
        test(s, "#import x + y: x, y, z", &["x", "y"]);

        // Blocks.
        test(s, "#{ let x = 1; { let y = 2; y }; x + y }", &["y"]);
        test(s, "#[#let x = 1]#x", &["x"]);

        // Field access.
        test(s, "#x.y.f(z)", &["x", "z"]);

        // Parenthesized expressions.
        test(s, "#f(x: 1)", &["f"]);
        test(s, "#(x: 1)", &[]);
        test(s, "#(x = 1)", &["x"]);
        test(s, "#(x += y)", &["x", "y"]);
        test(s, "#{ (x, z) = (y, 1) }", &["x", "y", "z"]);
        test(s, "#(x.at(y) = 5)", &["x", "y"]);
    }

    #[test]
    fn test_captures_in_math() {
        let mut scopes = Scopes::new(None);
        scopes.top.define("f", 0);
        scopes.top.define("x", 0);
        scopes.top.define("y", 0);
        scopes.top.define("z", 0);
        // Multi-letter variables are required for math.
        scopes.top.define("foo", 0);
        scopes.top.define("bar", 0);
        scopes.top.define("x-bar", 0);
        scopes.top.define("x_bar", 0);
        let s = &scopes;

        // Basic math identifier differences.
        test(s, "$ x f(z) $", &[]); // single letters not captured.
        test(s, "$ #x #f(z) $", &["f", "x", "z"]);
        test(s, "$ foo f(bar) $", &["bar", "foo"]);
        test(s, "$ #foo[#$bar$] $", &["bar", "foo"]);
        test(s, "$ #let foo = x; foo $", &["x"]);

        // Math idents don't have dashes/underscores
        test(s, "$ x-y x_y foo-x x_bar $", &["bar", "foo"]);
        test(s, "$ #x-bar #x_bar $", &["x-bar", "x_bar"]);

        // Named-params.
        test(s, "$ foo(bar: y) $", &["foo"]);
        test(s, "$ foo(x-y: 1, bar-z: 2) $", &["foo"]);

        // Field access in math.
        test(s, "$ foo.bar $", &["foo"]);
        test(s, "$ foo.x $", &["foo"]);
        test(s, "$ x.foo $", &["foo"]);
        test(s, "$ foo . bar $", &["bar", "foo"]);
        test(s, "$ foo.x.y.bar(z) $", &["foo"]);
        test(s, "$ foo.x-bar $", &["bar", "foo"]);
        test(s, "$ foo.x_bar $", &["bar", "foo"]);
        test(s, "$ #x_bar.x-bar $", &["x_bar"]);
    }
}
