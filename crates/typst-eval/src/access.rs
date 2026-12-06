use ecow::eco_format;
use typst_library::diag::{At, Hint, SourceResult, Trace, Tracepoint, bail};
use typst_library::foundations::{Dict, Value, WorldBindingExt};
use typst_syntax::Span;
use typst_syntax::ast::{self, AstNode};

use crate::{Eval, Vm, call_method_access, is_accessor_method};

/// Access an expression mutably.
pub(crate) trait Access {
    /// Access the expression's evaluated value mutably.
    fn access<'a>(self, vm: &'a mut Vm) -> SourceResult<&'a mut Value>;
}

impl Access for ast::Expr<'_> {
    fn access<'a>(self, vm: &'a mut Vm) -> SourceResult<&'a mut Value> {
        match self {
            Self::Ident(v) => v.access(vm),
            Self::Parenthesized(v) => v.access(vm),
            Self::FieldAccess(v) => v.access(vm),
            Self::FuncCall(v) => v.access(vm),
            _ => {
                let _ = self.eval(vm)?;
                bail!(self.span(), "cannot mutate a temporary value");
            }
        }
    }
}

impl Access for ast::Ident<'_> {
    fn access<'a>(self, vm: &'a mut Vm) -> SourceResult<&'a mut Value> {
        let span = self.span();
        let ident = self.as_str();
        if vm.inspected == Some(span)
            && let Ok(value) =
                vm.scopes.get(ident, vm.engine.world.silent_binding_guard())
        {
            vm.trace(value.clone());
        }

        vm.scopes.get_mut(&self, vm.engine.binding_guard(span)).at(span)
    }
}

impl Access for ast::Parenthesized<'_> {
    fn access<'a>(self, vm: &'a mut Vm) -> SourceResult<&'a mut Value> {
        self.expr().access(vm)
    }
}

impl Access for ast::FieldAccess<'_> {
    fn access<'a>(self, vm: &'a mut Vm) -> SourceResult<&'a mut Value> {
        access_dict(vm, self)?.at_mut(self.field().get()).at(self.span())
    }
}

impl Access for ast::FuncCall<'_> {
    fn access<'a>(self, vm: &'a mut Vm) -> SourceResult<&'a mut Value> {
        if let ast::Expr::FieldAccess(access) = self.callee() {
            let method = access.field();
            if is_accessor_method(&method) {
                if access.optional() {
                    bail_optional_assignment(access)?;
                }
                let span = self.span();
                let world = vm.world();
                let args = self.args().eval(vm)?.spanned(span);
                let value = access.target().access(vm)?;
                let result = call_method_access(value, &method, args, span);
                let point = || Tracepoint::call(method.get().clone());
                return result.trace(world, point, span);
            }
        }

        let _ = self.eval(vm)?;
        bail!(self.span(), "cannot mutate a temporary value");
    }
}

/// Fails for an assignment through an optional access, `a?.b = 1`, which has
/// no place to assign to if it short-circuits.
fn bail_optional_assignment(access: ast::FieldAccess) -> SourceResult<()> {
    bail!(
        access.span(),
        "cannot assign through an optional access";
        hint: "use `.` instead of `?.` to assign to a field"
    )
}

/// Accesses an expression mutably like [`Access`], but yields `None` if an
/// optional access in its chain short-circuits: when the target of a `?.` is
/// `none` or a dictionary without the field. Used for the targets of mutating
/// method calls, `a?.b.push(1)`.
pub(crate) fn access_chain<'a>(
    expr: ast::Expr,
    vm: &'a mut Vm,
) -> SourceResult<Option<&'a mut Value>> {
    if !has_optional_access(expr) {
        return expr.access(vm).map(Some);
    }

    match expr {
        ast::Expr::FieldAccess(access) => {
            let field = access.field();
            let target_span = access.target().span();
            let Some(target) = access_chain(access.target(), vm)? else {
                return Ok(None);
            };
            let target = match target {
                Value::None if access.optional() => return Ok(None),
                Value::Dict(dict) if access.optional() && !dict.contains(&field) => {
                    return Ok(None);
                }
                target => target,
            };
            dict_of(target, target_span)?
                .at_mut(&field)
                .at(access.span())
                .map(Some)
        }
        ast::Expr::FuncCall(call) => {
            let ast::Expr::FieldAccess(access) = call.callee() else {
                return expr.access(vm).map(Some);
            };
            let span = call.span();
            let method = access.field();
            let target = access.target();
            let optional = access.optional();

            // Look at the target before evaluating the arguments, which are
            // skipped if the chain short-circuits.
            if access_chain(target, vm)?
                .is_none_or(|value| optional && matches!(value, Value::None))
            {
                return Ok(None);
            }

            let world = vm.world();
            let args = call.args().eval(vm)?.spanned(span);
            let value = match access_chain(target, vm)? {
                Some(Value::None) if optional => return Ok(None),
                Some(value) => value,
                None => return Ok(None),
            };
            let result = call_method_access(value, &method, args, span);
            let point = || Tracepoint::call(method.get().clone());
            result.trace(world, point, span).map(Some)
        }
        _ => expr.access(vm).map(Some),
    }
}

/// Whether an access chain contains an optional access, `?.`, that can
/// short-circuit it. Parentheses end a chain.
pub(crate) fn has_optional_access(expr: ast::Expr) -> bool {
    match expr {
        ast::Expr::FieldAccess(access) => {
            access.optional() || has_optional_access(access.target())
        }
        ast::Expr::FuncCall(call) => has_optional_access(call.callee()),
        _ => false,
    }
}

pub(crate) fn access_dict<'a>(
    vm: &'a mut Vm,
    access: ast::FieldAccess,
) -> SourceResult<&'a mut Dict> {
    if access.optional() {
        bail_optional_assignment(access)?;
    }
    let target = access.target();
    dict_of(target.access(vm)?, target.span())
}

/// Treats the accessed target of a field assignment as a dictionary.
fn dict_of(value: &mut Value, span: Span) -> SourceResult<&mut Dict> {
    match value {
        Value::Dict(dict) => Ok(dict),
        Value::Record(record) => bail!(
            span, "cannot assign to a field of a record";
            hint: "create a new one with {}(..)", record.ty.name()
        ),
        value => {
            let ty = value.ty();
            if matches!(
                value, // those types have their own field getters
                Value::Symbol(_)
                    | Value::Content(_)
                    | Value::Module(_)
                    | Value::Func(_)
                    | Value::Args(_)
            ) {
                bail!(span, "cannot mutate fields on {ty}");
            } else if typst_library::foundations::fields_on(&ty).is_empty() {
                bail!(span, "{ty} does not have accessible fields");
            } else {
                // type supports static fields, which don't yet have
                // setters
                Err(eco_format!("fields on {ty} are not yet mutable"))
                    .hint(eco_format!(
                        "try creating a new {ty} with the updated field value instead"
                    ))
                    .at(span)
            }
        }
    }
}
