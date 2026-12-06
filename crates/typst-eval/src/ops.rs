use std::sync::Arc;

use ecow::{EcoVec, eco_format, eco_vec};
use typst_library::diag::{
    At, HintedStrResult, SourceDiagnostic, SourceResult, bail, error,
};
use typst_library::foundations::{
    Array, Dict, IntoValue, NormalBindingGuard, Pattern, Str, Type, Value, ops,
};
use typst_syntax::Span;
use typst_syntax::ast::{self, AstNode};

use crate::call::is_call;
use crate::{Access, Eval, Leaves, Matched, Vm, access_dict, match_pattern};

impl Eval for ast::Unary<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let expr = self.expr();
        let value = expr.eval(vm).map_err(|err| {
            overflowing_int_negation_error(self, expr).err().unwrap_or(err)
        })?;
        let result = match self.op() {
            ast::UnOp::Pos => ops::pos(value),
            ast::UnOp::Neg => ops::neg(value),
            ast::UnOp::Not => ops::not(value),
        };
        result.at(self.span())
    }
}

impl Eval for ast::Binary<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        match self.op() {
            ast::BinOp::Add => apply_binary(self, vm, ops::add),
            ast::BinOp::Sub => apply_binary(self, vm, ops::sub),
            ast::BinOp::Mul => apply_binary(self, vm, ops::mul),
            ast::BinOp::Div => apply_binary(self, vm, ops::div),
            ast::BinOp::And => apply_binary(self, vm, ops::and),
            ast::BinOp::Or => apply_binary(self, vm, ops::or),
            ast::BinOp::Eq => apply_binary(self, vm, ops::eq),
            ast::BinOp::Neq => apply_binary(self, vm, ops::neq),
            ast::BinOp::Lt => apply_binary(self, vm, ops::lt),
            ast::BinOp::Leq => apply_binary(self, vm, ops::leq),
            ast::BinOp::Gt => apply_binary(self, vm, ops::gt),
            ast::BinOp::Geq => apply_binary(self, vm, ops::geq),
            ast::BinOp::In => {
                apply_binary_with(self, vm, |guard, a, b| ops::in_(guard, a, b))
            }
            ast::BinOp::NotIn => {
                apply_binary_with(self, vm, |guard, a, b| ops::not_in(guard, a, b))
            }
            ast::BinOp::Is => apply_is(self, vm, true),
            ast::BinOp::IsNot => apply_is(self, vm, false),
            ast::BinOp::Union => apply_binary(self, vm, ops::union),
            ast::BinOp::Coalesce => match self.lhs().eval(vm)? {
                Value::None => self.rhs().eval(vm),
                lhs => Ok(lhs),
            },
            ast::BinOp::Assign => apply_assignment(self, vm, |_, b| Ok(b)),
            ast::BinOp::AddAssign => apply_assignment(self, vm, ops::add),
            ast::BinOp::SubAssign => apply_assignment(self, vm, ops::sub),
            ast::BinOp::MulAssign => apply_assignment(self, vm, ops::mul),
            ast::BinOp::DivAssign => apply_assignment(self, vm, ops::div),
        }
    }
}

/// Apply a basic binary operation.
fn apply_binary(
    binary: ast::Binary,
    vm: &mut Vm,
    op: fn(Value, Value) -> HintedStrResult<Value>,
) -> SourceResult<Value> {
    let lhs = binary.lhs().eval(vm)?;

    // Short-circuit boolean operations.
    if (binary.op() == ast::BinOp::And && lhs == false.into_value())
        || (binary.op() == ast::BinOp::Or && lhs == true.into_value())
    {
        return Ok(lhs);
    }

    let rhs = binary.rhs().eval(vm)?;
    op(lhs, rhs).at(binary.span())
}

/// Apply a basic binary operation with a [`BindingGuard`].
///
/// [`BindingGuard`]: typst_library::foundations::BindingGuard
fn apply_binary_with(
    binary: ast::Binary,
    vm: &mut Vm,
    op: fn(NormalBindingGuard, Value, Value) -> HintedStrResult<Value>,
) -> SourceResult<Value> {
    let lhs = binary.lhs().eval(vm)?;
    let rhs = binary.rhs().eval(vm)?;
    op(vm.engine.binding_guard(Span::detached()), lhs, rhs).at(binary.span())
}

impl Eval for ast::OptionalType<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let ty = self.ty().eval(vm)?;
        ops::union(ty, Value::None).at(self.span())
    }
}

impl Eval for ast::GenericType<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let base = self.base();
        let ty = match base.eval(vm)? {
            Value::Type(ty) => ty,
            _ => bail!(base.span(), "only array and dictionary take type arguments"),
        };

        let mut args = vec![];
        for arg in self.args() {
            let value = arg.eval(vm)?;
            args.push(Pattern::new(value).at(arg.span())?);
        }

        let pattern = if ty == Type::of::<Array>() {
            let [elem] = <[Pattern; 1]>::try_from(args).map_err(|_| {
                eco_vec![error!(
                    self.span(),
                    "array takes one type argument, the type of its elements"
                )]
            })?;
            Pattern::Array(Arc::new(elem))
        } else if ty == Type::of::<Dict>() {
            let value = match args.len() {
                1 => args.pop().unwrap(),
                2 => {
                    let key = self.args().next().unwrap();
                    if !matches!(&args[0], Pattern::Type(ty) if *ty == Type::of::<Str>())
                    {
                        bail!(
                            key.span(), "dictionary keys are always strings";
                            hint: "write `dictionary<V>` or `dictionary<str, V>`"
                        );
                    }
                    args.pop().unwrap()
                }
                _ => bail!(
                    self.span(),
                    "dictionary takes one or two type arguments, \
                     the type of its values and optionally the type of its keys"
                ),
            };
            Pattern::Dict(Arc::new(value))
        } else {
            bail!(base.span(), "only array and dictionary take type arguments");
        };
        Ok(Value::dynamic(pattern))
    }
}

impl Eval for ast::FuncType<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let mut params = EcoVec::new();
        for param in self.params() {
            let value = param.eval(vm)?;
            params.push(Pattern::new(value).at(param.span())?);
        }
        let returns = self.returns();
        let value = returns.eval(vm)?;
        let returns = Pattern::new(value).at(returns.span())?;
        Ok(Value::dynamic(Pattern::func(params, returns)))
    }
}

/// Test a value against a pattern with `is` or `is not`.
fn apply_is(binary: ast::Binary, vm: &mut Vm, expected: bool) -> SourceResult<Value> {
    let lhs = binary.lhs().eval(vm)?;

    let rhs = binary.rhs();
    let (value, span) = match binary.pattern() {
        Some(pattern) => match is_call(vm, pattern)? {
            Some(value) => (value, pattern.span()),
            None => {
                // Only a constructor pattern can bind names here, as the
                // parser ensures for other patterns.
                if !pattern.bindings().is_empty() {
                    return Err(misplaced_bindings(pattern.span(), expected));
                }
                let matched = match_pattern(vm, pattern, lhs, Leaves::Literals)?;
                return Ok(Value::Bool(matches!(matched, Matched::Yes(_)) == expected));
            }
        },
        None => {
            let value =
                rhs.eval(vm).map_err(|errors| unbound_is_name(vm, rhs, errors))?;
            (value, rhs.span())
        }
    };
    let pattern = Pattern::new(value).at(span)?;
    Ok(Value::Bool(pattern.test(&lhs, vm.context.styles().ok()) == expected))
}

/// The error for a constructor pattern that destructures and binds names
/// where they cannot be used, outside the condition of `if` or `while` or
/// after `is not`.
#[cold]
pub(crate) fn misplaced_bindings(span: Span, positive: bool) -> EcoVec<SourceDiagnostic> {
    let error = if positive {
        error!(
            span, "bindings from `is` are only available in `if` and `while` conditions";
            hint: "a condition passes them on only through `and`, \
                   as in `if p is (x, y) and x > 0`"
        )
    } else {
        error!(span, "`is not` cannot bind names")
    };
    eco_vec![
        error.with_hint(
            "to only test the shape, use `_` instead of names, as in `(_, _)`"
        )
    ]
}

/// Explains that a name after `is` is a value to test against, not a new
/// binding, if it is not defined.
#[cold]
fn unbound_is_name(
    vm: &Vm,
    rhs: ast::Expr,
    mut errors: EcoVec<SourceDiagnostic>,
) -> EcoVec<SourceDiagnostic> {
    if let ast::Expr::Ident(ident) = rhs
        && vm.scopes.get_binding(&ident).is_err()
    {
        let name = ident.as_str();
        for error in errors.make_mut() {
            error.hint("after `is`, a bare name is a value to test against, like `int`");
            error.hint(eco_format!(
                "new names are only bound inside parentheses, as in `is ({name}, ..)`"
            ));
        }
    }
    errors
}

/// Apply an assignment operation.
fn apply_assignment(
    binary: ast::Binary,
    vm: &mut Vm,
    op: fn(Value, Value) -> HintedStrResult<Value>,
) -> SourceResult<Value> {
    let rhs = binary.rhs().eval(vm)?;
    let lhs = binary.lhs();

    // An assignment to a dictionary field is different from a normal access
    // since it can create the field instead of just modifying it.
    if binary.op() == ast::BinOp::Assign
        && let ast::Expr::FieldAccess(access) = lhs
    {
        let dict = access_dict(vm, access)?;
        dict.insert(access.field().get().clone().into(), rhs);
        return Ok(Value::None);
    }

    let location = binary.lhs().access(vm)?;
    let lhs = std::mem::take(&mut *location);
    *location = op(lhs, rhs).at(binary.span())?;
    Ok(Value::None)
}

/// Error for an overflowing positive integer that was negated.
#[cold]
fn overflowing_int_negation_error(
    unary: ast::Unary,
    expr: ast::Expr,
) -> SourceResult<()> {
    if let ast::Expr::Int(int) = expr
        && unary.op() == ast::UnOp::Neg
        && let Err(ast::IntLiteralError::PosOverflow { base, max_plus_one }) = int.get()
    {
        if max_plus_one {
            bail!(
                unary.span(),
                "cannot write minimum integer manually";
                hint: "Typst integers are always initially positive";
                hint: "2^63 does not fit into a signed 64-bit integer";
                hint: "try writing `int.min`";
            );
        } else {
            let mut error = error!(
                unary.span(),
                "integer value is too small";
                hint: "value does not fit into a signed 64-bit integer";
            );
            if base.is_none() {
                error.hint(
                    "a floating point number could approximately represent this value",
                );
                error.hint(eco_format!(
                    "you can use a floating point number by appending a dot: `{}.`",
                    expr.to_untyped().leaf_text()
                ));
            }
            bail!(error);
        }
    }
    Ok(())
}
