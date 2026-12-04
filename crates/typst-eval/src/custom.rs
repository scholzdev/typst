use ecow::EcoVec;
use typst_library::diag::{At, SourceResult, bail};
use typst_library::foundations::{
    Capturer, CustomBody, CustomField, CustomType, CustomTypeDef, Func, Pattern, Type,
    Value, custom_field_id,
};
use typst_syntax::ast::{self, AstNode};

use crate::{CapturesVisitor, Eval, Vm};

/// Evaluates a type definition and binds the type to its name.
pub(crate) fn eval_type_def(
    vm: &mut Vm,
    binding: ast::LetBinding,
    def: ast::TypeDef,
) -> SourceResult<()> {
    let name = def.name();
    let fields = eval_fields(vm, def.params())?;

    let captured = {
        let mut visitor = CapturesVisitor::new(Some(&vm.scopes), Capturer::Function);
        visitor.visit(binding.to_untyped());
        visitor.finish()
    };

    let ty = CustomType::new(CustomTypeDef {
        name: name.get().clone(),
        fields,
        node: def.to_untyped().clone(),
        captured,
    });

    // The body sees the type under its name, but the name is not part of the
    // type's scope.
    vm.scopes.enter();
    vm.define(name, Type::from(ty.clone()));
    vm.scopes.enter();
    let body = def.body().map(|body| eval_body(vm, body)).transpose();
    let scope = std::mem::take(&mut vm.scopes.top);
    vm.scopes.exit();
    vm.scopes.exit();
    let show = body?.flatten();

    // `point.fill` reads a binding or, with context, a settable field. A name
    // that is both would be ambiguous.
    for (name, binding) in scope.iter() {
        if ty.field_index(name).is_some() {
            bail!(
                binding.span(),
                "a binding in the body of a type cannot have the name of a field";
                hint: "{name} is a field of {}", ty.name()
            );
        }
    }

    ty.set_body(CustomBody { scope, show });
    vm.define(name, Type::from(ty));
    Ok(())
}

/// Evaluates the fields of a type from its parameter list.
fn eval_fields(vm: &mut Vm, params: ast::Params) -> SourceResult<EcoVec<CustomField>> {
    let mut fields = EcoVec::new();
    for param in params.children() {
        let (ident, default) = match param {
            ast::Param::Pos(pattern) => {
                let pattern = match pattern {
                    ast::Pattern::Typed(typed) => typed.pattern(),
                    pattern => pattern,
                };
                let ast::Pattern::Normal(ast::Expr::Ident(ident)) = pattern else {
                    bail!(pattern.span(), "expected a field name");
                };
                (ident, None)
            }
            ast::Param::Named(named) => (named.name(), Some(named.expr())),
            ast::Param::Spread(spread) => {
                bail!(spread.span(), "a type cannot have an argument sink")
            }
        };

        let hint = match param.hint() {
            Some(hint) => Some(Pattern::new(hint.eval(vm)?).at(hint.span())?),
            None => None,
        };

        let default = match default {
            Some(expr) => {
                let value = expr.eval(vm)?;
                Some(match &hint {
                    Some(hint) => {
                        hint.cast(value, vm.context.styles().ok()).at(expr.span())?
                    }
                    None => value,
                })
            }
            None => None,
        };

        if custom_field_id(fields.len()).is_none() {
            bail!(param.span(), "a type can have at most {} fields", fields.len());
        }

        fields.push(CustomField {
            name: ident.get().clone(),
            hint,
            default,
            span: param.span(),
        });
    }

    Ok(fields)
}

/// Evaluates the body of a type, defining its bindings in the current scope.
/// Returns the default show rule, if the body has one.
fn eval_body(vm: &mut Vm, body: ast::CodeBlock) -> SourceResult<Option<Func>> {
    let mut show: Option<Func> = None;
    for expr in body.body().exprs() {
        if let ast::Expr::ShowRule(rule) = expr
            && rule.selector().is_none()
        {
            if show.is_some() {
                bail!(rule.span(), "a type can only have one default show rule");
            }
            let transform = rule.transform();
            let Value::Func(func) = transform.eval(vm)? else {
                bail!(
                    transform.span(),
                    "the default show rule of a type must be a function";
                    hint: "try `show: it => ..`"
                );
            };
            show = Some(func);
            continue;
        }

        let value = expr.eval(vm)?;
        if vm.flow.is_some() {
            bail!(expr.span(), "control flow is not allowed in the body of a type");
        }
        if !matches!(value, Value::None) {
            bail!(
                expr.span(),
                "the body of a type can only define bindings and a default show rule";
                hint: "this expression produces a value of type {}", value.ty()
            );
        }
    }

    Ok(show)
}
