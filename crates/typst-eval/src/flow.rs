use ecow::{EcoVec, eco_format, eco_vec};
use typst_library::diag::{At, SourceDiagnostic, SourceResult, bail, error};
use typst_library::foundations::{
    Array, CustomElem, CustomType, Dict, EnumType, IntoValue, Pattern, Repr, Str, Value,
    dict, ops, repr,
};
use typst_syntax::ast::{self, AstNode};
use typst_syntax::{Span, SyntaxKind, SyntaxNode};
use unicode_segmentation::UnicodeSegmentation;

use crate::code::access_field_link;
use crate::{Bindings, Eval, Leaves, Matched, Vm, define, destructure, match_pattern};

/// The maximum number of loop iterations.
const MAX_ITERATIONS: usize = 10_000;

/// A control flow event that occurred during evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum FlowEvent {
    /// Stop iteration in a loop.
    Break(Span),
    /// Skip the remainder of the current iteration in a loop.
    Continue(Span),
    /// Stop execution of a function early, optionally returning an explicit
    /// value. The final boolean indicates whether the return was conditional.
    Return(Span, Option<Value>, bool),
}

impl FlowEvent {
    /// Return an error stating that this control flow is forbidden.
    pub fn forbidden(&self) -> SourceDiagnostic {
        match *self {
            Self::Break(span) => {
                error!(span, "cannot break outside of loop")
            }
            Self::Continue(span) => {
                error!(span, "cannot continue outside of loop")
            }
            Self::Return(span, _, _) => {
                error!(span, "cannot return outside of function")
            }
        }
    }
}

impl Eval for ast::Conditional<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let output = match test_condition(vm, self.condition())? {
            Some(bindings) => eval_bound(vm, bindings, self.if_body())?,
            None => match self.else_body() {
                Some(else_body) => else_body.eval(vm)?,
                None => Value::None,
            },
        };

        // Mark the return as conditional.
        if let Some(FlowEvent::Return(_, _, conditional)) = &mut vm.flow {
            *conditional = true;
        }

        Ok(output)
    }
}

/// Tests the condition of an `if` or `while`. If it holds, yields the bindings
/// to define for the body, which are empty for a boolean condition.
fn test_condition<'a>(
    vm: &mut Vm,
    condition: ast::Condition<'a>,
) -> SourceResult<Option<Bindings<'a>>> {
    match condition {
        ast::Condition::Bool(expr) => {
            let holds = expr.eval(vm)?.cast::<bool>().at(expr.span())?;
            Ok(holds.then(Bindings::new))
        }
        ast::Condition::Let(cond) => {
            let value = match cond.shorthand() {
                Some(path) => match eval_path(vm, path)? {
                    Some(value) => value,
                    None => return Ok(None),
                },
                None => cond.scrutinee().eval(vm)?,
            };
            match_let(vm, cond.pattern(), value)
        }
    }
}

/// Evaluates the path of a shorthand `if let a.b`. Yields `None` if the path
/// runs into `none` or into a dictionary without the next key.
fn eval_path(vm: &mut Vm, path: ast::Expr) -> SourceResult<Option<Value>> {
    let ast::Expr::FieldAccess(access) = path else {
        return path.eval(vm).map(Some);
    };
    match eval_path(vm, access.target())? {
        Some(target) => access_field_link(vm, target, access.field(), true),
        None => Ok(None),
    }
}

/// Matches the pattern of an `if let` or `while let` like a match arm, except
/// that a bare binding (`x` or `_`) does not match `none`.
fn match_let<'a>(
    vm: &mut Vm,
    pattern: ast::Pattern<'a>,
    value: Value,
) -> SourceResult<Option<Bindings<'a>>> {
    let alternatives = match pattern {
        ast::Pattern::Or(or) => or.alternatives().collect(),
        pattern => vec![pattern],
    };

    for alternative in alternatives {
        if matches!(value, Value::None) && is_bare_binding(alternative) {
            continue;
        }
        if let Matched::Yes(bindings) =
            match_pattern(vm, alternative, value.clone(), Leaves::Literals)?
        {
            return Ok(Some(bindings));
        }
    }

    Ok(None)
}

/// Whether a pattern binds or discards any value without looking at it.
fn is_bare_binding(pattern: ast::Pattern) -> bool {
    match pattern {
        ast::Pattern::Normal(ast::Expr::Ident(_)) | ast::Pattern::Placeholder(_) => true,
        ast::Pattern::Parenthesized(parens) => is_bare_binding(parens.pattern()),
        _ => false,
    }
}

/// Evaluates a body in a fresh scope with the given bindings defined.
fn eval_bound(vm: &mut Vm, bindings: Bindings, body: ast::Expr) -> SourceResult<Value> {
    if bindings.is_empty() {
        return body.eval(vm);
    }
    vm.scopes.enter();
    let output = define(vm, bindings).and_then(|()| body.eval(vm));
    vm.scopes.exit();
    output
}

impl Eval for ast::MatchExpr<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let value = self.scrutinee().eval(vm)?;
        let mut output = None;

        for arm in self.arms() {
            let Matched::Yes(bindings) =
                match_pattern(vm, arm.pattern(), value.clone(), Leaves::Literals)?
            else {
                continue;
            };

            vm.scopes.enter();
            let applied = eval_arm(vm, arm, bindings);
            vm.scopes.exit();

            if let Some(value) = applied? {
                output = Some(value);
                break;
            }
        }

        // Mark the return as conditional.
        if let Some(FlowEvent::Return(_, _, conditional)) = &mut vm.flow {
            *conditional = true;
        }

        if let Some(output) = output {
            return Ok(output);
        }

        // An enum variant that no arm handles is a mistake, unlike other
        // values, for which the match yields `none`.
        match &value {
            Value::Variant(variant) => {
                Err(unmatched_variant(vm, self, variant.enum_type(), &value)?)
            }
            Value::Content(content)
                if let Some(elem) = content.to_packed::<CustomElem>()
                    && let Some((enum_, _)) = elem.ty.owner() =>
            {
                Err(unmatched_variant(vm, self, &enum_.clone(), &value)?)
            }
            _ => Ok(Value::None),
        }
    }
}

/// The error for a value of an enum that no arm of a match handles. It lists
/// the variants that no unguarded arm handles completely.
#[cold]
#[inline(never)]
fn unmatched_variant(
    vm: &mut Vm,
    expr: ast::MatchExpr,
    enum_: &EnumType,
    value: &Value,
) -> SourceResult<EcoVec<SourceDiagnostic>> {
    let mut handled = vec![false; enum_.variants().len()];
    for arm in expr.arms().filter(|arm| arm.guard().is_none()) {
        mark_handled(vm, arm.pattern(), enum_, &mut handled)?;
    }

    let missing: Vec<_> = (0..handled.len())
        .filter(|&index| !handled[index])
        .map(|index| eco_format!("`{}`", enum_.variant_pattern(index)))
        .collect();
    let arms = if missing.len() == 1 { "an arm" } else { "arms" };
    Ok(eco_vec![
        error!(expr.scrutinee().span(), "no arm matches {}", value.repr()).with_hint(
            eco_format!(
                "add {arms} for {}, or a `_ => ..` arm",
                repr::separated_list(&missing, "and"),
            )
        )
    ])
}

/// Marks the variants of an enum that a pattern handles completely: unit
/// variants it compares with and variants with fields it destructures with
/// patterns that match anything or tests the type of.
fn mark_handled(
    vm: &mut Vm,
    pattern: ast::Pattern,
    enum_: &EnumType,
    handled: &mut [bool],
) -> SourceResult<()> {
    match pattern {
        ast::Pattern::Normal(ast::Expr::Ident(_)) => {}
        ast::Pattern::Normal(expr) => {
            if let Value::Variant(other) = expr.eval(vm)?
                && other.enum_type() == enum_
            {
                handled[other.index()] = true;
            }
        }
        ast::Pattern::Parenthesized(parenthesized) => {
            mark_handled(vm, parenthesized.pattern(), enum_, handled)?;
        }
        ast::Pattern::Or(or) => {
            for alternative in or.alternatives() {
                mark_handled(vm, alternative, enum_, handled)?;
            }
        }
        ast::Pattern::Constructor(constructor) => {
            let irrefutable = constructor.fields().items().all(|item| match item {
                ast::DestructuringItem::Pattern(pattern) => irrefutable(pattern),
                ast::DestructuringItem::Named(named) => irrefutable(named.pattern()),
                ast::DestructuringItem::Spread(_) => true,
            });
            if irrefutable && let Value::Type(ty) = constructor.path().eval(vm)? {
                mark_type(&Pattern::Type(ty), enum_, handled);
            }
        }
        ast::Pattern::Typed(typed) if irrefutable(typed.pattern()) => {
            let hint = typed.hint();
            let hint = Pattern::new(hint.eval(vm)?).at(hint.span())?;
            mark_type(&hint, enum_, handled);
        }
        _ => {}
    }
    Ok(())
}

/// Marks the variants of an enum whose values all match a type hint.
fn mark_type(pattern: &Pattern, enum_: &EnumType, handled: &mut [bool]) {
    match pattern {
        Pattern::Type(ty) if ty.to_enum() == Some(enum_) => handled.fill(true),
        Pattern::Type(ty) => {
            if let Some((owner, index)) = ty.to_custom().and_then(CustomType::owner)
                && owner == enum_
            {
                handled[index] = true;
            }
        }
        Pattern::Value(Value::Variant(variant)) if variant.enum_type() == enum_ => {
            handled[variant.index()] = true;
        }
        Pattern::Union(alternatives) => {
            for alternative in alternatives {
                mark_type(alternative, enum_, handled);
            }
        }
        _ => {}
    }
}

/// Whether a pattern matches any value.
fn irrefutable(pattern: ast::Pattern) -> bool {
    match pattern {
        ast::Pattern::Normal(ast::Expr::Ident(_)) | ast::Pattern::Placeholder(_) => true,
        ast::Pattern::Parenthesized(parenthesized) => {
            irrefutable(parenthesized.pattern())
        }
        ast::Pattern::Or(or) => or.alternatives().any(irrefutable),
        _ => false,
    }
}

/// Defines an arm's bindings and evaluates its body, unless its guard fails.
fn eval_arm(
    vm: &mut Vm,
    arm: ast::MatchArm,
    bindings: Bindings,
) -> SourceResult<Option<Value>> {
    define(vm, bindings)?;

    if let Some(guard) = arm.guard()
        && !guard.eval(vm)?.cast::<bool>().at(guard.span())?
    {
        return Ok(None);
    }

    arm.body().eval(vm).map(Some)
}

impl Eval for ast::TryExpr<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let depth = vm.scopes.scopes.len();
        let flow = vm.flow.clone();
        let output = match self.body().eval(vm) {
            Err(errors) if errors.iter().all(|error| !error.uncatchable) => {
                // A failed block skips exiting the scopes it entered, and its
                // control flow event never takes effect.
                while vm.scopes.scopes.len() > depth {
                    vm.scopes.exit();
                }
                vm.flow = flow;

                let error = error_value(&errors);
                match self.binding() {
                    Some(name) => {
                        vm.scopes.enter();
                        vm.define(name, error);
                        let output = self.catch_body().eval(vm);
                        vm.scopes.exit();
                        output?
                    }
                    None => self.catch_body().eval(vm)?,
                }
            }
            result => result?,
        };

        // Mark the return as conditional.
        if let Some(FlowEvent::Return(_, _, conditional)) = &mut vm.flow {
            *conditional = true;
        }

        Ok(output)
    }
}

/// The value a catch block receives for the errors of its try block: the
/// message and hints of the first error, and the same for every error under
/// `errors`.
fn error_value(errors: &[SourceDiagnostic]) -> Dict {
    let describe = |error: &SourceDiagnostic| {
        let hints: Array = error
            .hints
            .iter()
            .map(|hint| Str::from(hint.v.clone()).into_value())
            .collect();
        dict! { "message" => Str::from(error.message.clone()), "hints" => hints }
    };
    let mut value = errors.first().map(describe).unwrap_or_default();
    let all: Array = errors.iter().map(|error| describe(error).into_value()).collect();
    value.insert("errors".into(), all.into_value());
    value
}

impl Eval for ast::WhileLoop<'_> {
    type Output = Value;

    #[typst_macros::time(name = "while loop", span = self.span())]
    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let flow = vm.flow.take();
        let mut output = Value::None;
        let mut i = 0;

        let condition = self.condition();
        let body = self.body();

        while let Some(bindings) = test_condition(vm, condition)? {
            if i == 0 && !can_diverge(body.to_untyped()) {
                match condition {
                    ast::Condition::Bool(expr) if is_invariant(expr.to_untyped()) => {
                        bail!(expr.span(), "condition is always true");
                    }
                    ast::Condition::Let(cond)
                        if is_invariant(cond.scrutinee().to_untyped()) =>
                    {
                        bail!(cond.span(), "pattern always matches");
                    }
                    _ => {}
                }
            }
            if i >= MAX_ITERATIONS {
                bail!(error!(self.span(), "loop seems to be infinite").uncatchable());
            }

            let value = eval_bound(vm, bindings, body)?;
            output = ops::join(output, value).at(body.span())?;

            match vm.flow {
                Some(FlowEvent::Break(_)) => {
                    vm.flow = None;
                    break;
                }
                Some(FlowEvent::Continue(_)) => vm.flow = None,
                Some(FlowEvent::Return(..)) => break,
                None => {}
            }

            i += 1;
        }

        if flow.is_some() {
            vm.flow = flow;
        }

        // Mark the return as conditional.
        if let Some(FlowEvent::Return(_, _, conditional)) = &mut vm.flow {
            *conditional = true;
        }

        Ok(output)
    }
}

impl Eval for ast::ForLoop<'_> {
    type Output = Value;

    #[typst_macros::time(name = "for loop", span = self.span())]
    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let flow = vm.flow.take();
        let mut output = Value::None;

        macro_rules! iter {
            (for $pat:ident in $iterable:expr) => {{
                vm.scopes.enter();

                for value in $iterable {
                    destructure(vm, $pat, value.into_value())?;

                    let body = self.body();
                    let value = body.eval(vm)?;
                    output = ops::join(output, value).at(body.span())?;

                    match vm.flow {
                        Some(FlowEvent::Break(_)) => {
                            vm.flow = None;
                            break;
                        }
                        Some(FlowEvent::Continue(_)) => vm.flow = None,
                        Some(FlowEvent::Return(..)) => break,
                        None => {}
                    }
                }

                vm.scopes.exit();
            }};
        }

        let pattern = self.pattern();
        let iterable = self.iterable().eval(vm)?;
        let iterable_type = iterable.ty();

        use ast::Pattern;
        match (pattern, iterable) {
            (_, Value::Array(array)) => {
                // Iterate over values of array.
                iter!(for pattern in array);
            }
            (_, Value::Dict(dict)) => {
                // Iterate over key-value pairs of dict.
                iter!(for pattern in dict.iter());
            }
            (Pattern::Normal(_) | Pattern::Placeholder(_), Value::Str(str)) => {
                // Iterate over graphemes of string.
                iter!(for pattern in str.as_str().graphemes(true));
            }
            (Pattern::Normal(_) | Pattern::Placeholder(_), Value::Bytes(bytes)) => {
                // Iterate over the integers of bytes.
                iter!(for pattern in bytes.as_slice());
            }
            (Pattern::Destructuring(_), Value::Str(_) | Value::Bytes(_)) => {
                bail!(pattern.span(), "cannot destructure values of {iterable_type}");
            }
            _ => {
                bail!(self.iterable().span(), "cannot loop over {iterable_type}");
            }
        }

        if flow.is_some() {
            vm.flow = flow;
        }

        // Mark the return as conditional.
        if let Some(FlowEvent::Return(_, _, conditional)) = &mut vm.flow {
            *conditional = true;
        }

        Ok(output)
    }
}

impl Eval for ast::LoopBreak<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        if vm.flow.is_none() {
            vm.flow = Some(FlowEvent::Break(self.span()));
        }
        Ok(Value::None)
    }
}

impl Eval for ast::LoopContinue<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        if vm.flow.is_none() {
            vm.flow = Some(FlowEvent::Continue(self.span()));
        }
        Ok(Value::None)
    }
}

impl Eval for ast::FuncReturn<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let value = self.body().map(|body| body.eval(vm)).transpose()?;
        if vm.flow.is_none() {
            vm.flow = Some(FlowEvent::Return(self.span(), value, false));
        }
        Ok(Value::None)
    }
}

/// Whether the expression always evaluates to the same value.
fn is_invariant(expr: &SyntaxNode) -> bool {
    match expr.cast() {
        Some(ast::Expr::Ident(_)) => false,
        Some(ast::Expr::MathIdent(_)) => false,
        Some(ast::Expr::FieldAccess(access)) => {
            is_invariant(access.target().to_untyped())
        }
        Some(ast::Expr::FuncCall(call)) => {
            is_invariant(call.callee().to_untyped())
                && is_invariant(call.args().to_untyped())
        }
        _ => expr.children().all(is_invariant),
    }
}

/// Whether the expression contains a break or return.
fn can_diverge(expr: &SyntaxNode) -> bool {
    matches!(expr.kind(), SyntaxKind::Break | SyntaxKind::Return)
        || expr.children().any(can_diverge)
}
