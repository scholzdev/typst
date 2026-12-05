use ecow::EcoVec;
use typst_library::diag::{At, SourceResult, bail};
use typst_library::foundations::{
    Capturer, CustomBody, CustomField, CustomType, CustomTypeDef, EnumType, EnumTypeDef,
    EnumVariantDef, Func, Pattern, Scope, Type, Value, custom_field_id,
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

    let ty = CustomType::new(CustomTypeDef {
        name: name.get().clone(),
        fields,
        node: def.to_untyped().clone(),
        captured: captures(vm, binding),
        owner: None,
    });

    let (scope, show) =
        eval_body(vm, name, Type::from(ty.clone()), def.body(), Owner::Type)?;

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

/// Evaluates an enum definition and binds the enum to its name.
pub(crate) fn eval_enum_def(
    vm: &mut Vm,
    binding: ast::LetBinding,
    def: ast::EnumDef,
) -> SourceResult<()> {
    let name = def.name();
    let mut variants = EcoVec::new();
    for variant in def.variants().children() {
        let fields = match variant.params() {
            Some(params) if params.children().next().is_none() => bail!(
                params.span(),
                "a variant with fields must have at least one field";
                hint: "write the variant without parentheses: `{}`",
                variant.name().get()
            ),
            Some(params) => Some(eval_fields(vm, params)?),
            None => None,
        };
        variants.push(EnumVariantDef {
            name: variant.name().get().clone(),
            fields,
            node: variant.to_untyped().clone(),
        });
    }
    if variants.is_empty() {
        bail!(def.variants().span(), "an enum must have at least one variant");
    }

    let owner = Owner::Enum {
        content: variants.iter().any(|variant| variant.fields.is_some()),
    };
    let ty = EnumType::new(EnumTypeDef {
        name: name.get().clone(),
        variants,
        node: def.to_untyped().clone(),
        captured: captures(vm, binding),
    });

    let (scope, show) = eval_body(vm, name, Type::from(ty.clone()), def.body(), owner)?;

    // `art.info` reads a variant or a binding, so their names must differ.
    // And like in the body of a type, a binding cannot have the name of a
    // field, here of any variant.
    for (name, binding) in scope.iter() {
        if ty.variant_index(name).is_some() {
            bail!(
                binding.span(),
                "a binding in the body of an enum cannot have the name of a variant";
                hint: "{name} is a variant of {}", ty.name()
            );
        }
        if let Some(custom) = ty.variant_types().find(|c| c.field_index(name).is_some()) {
            bail!(
                binding.span(),
                "a binding in the body of an enum cannot have the name of a field";
                hint: "{name} is a field of {}", custom.name()
            );
        }
    }

    ty.set_body(scope, show);
    vm.define(name, Type::from(ty));
    Ok(())
}

/// The values a type or enum definition captures from outer scopes.
fn captures(vm: &Vm, binding: ast::LetBinding) -> Scope {
    let mut visitor = CapturesVisitor::new(Some(&vm.scopes), Capturer::Function);
    visitor.visit(binding.to_untyped());
    visitor.finish()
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

/// What a definition with a body defines.
#[derive(Copy, Clone, Eq, PartialEq)]
enum Owner {
    Type,
    /// An enum, which has instances that are content if it has variants with
    /// fields.
    Enum {
        content: bool,
    },
}

impl Owner {
    /// The kind of definition with its article, like "a type".
    fn name(self) -> &'static str {
        match self {
            Self::Type => "a type",
            Self::Enum { .. } => "an enum",
        }
    }
}

/// Evaluates the body of a type or enum definition, if there is one. The body
/// sees the type under its name, but the name is not part of the returned
/// scope of the body's bindings. Also returns the default show rule, if the
/// body has one.
fn eval_body(
    vm: &mut Vm,
    name: ast::Ident,
    ty: Type,
    body: Option<ast::CodeBlock>,
    owner: Owner,
) -> SourceResult<(Scope, Option<Func>)> {
    vm.scopes.enter();
    vm.define(name, ty);
    vm.scopes.enter();
    let show = body.map(|body| eval_body_exprs(vm, body, owner)).transpose();
    let scope = std::mem::take(&mut vm.scopes.top);
    vm.scopes.exit();
    vm.scopes.exit();
    Ok((scope, show?.flatten()))
}

/// Evaluates the expressions of a definition's body, defining its bindings in
/// the current scope. Returns the default show rule, if the body has one.
fn eval_body_exprs(
    vm: &mut Vm,
    body: ast::CodeBlock,
    owner: Owner,
) -> SourceResult<Option<Func>> {
    let what = owner.name();
    let mut show: Option<Func> = None;
    for expr in body.body().exprs() {
        if let ast::Expr::ShowRule(rule) = expr
            && rule.selector().is_none()
        {
            if owner == (Owner::Enum { content: false }) {
                bail!(
                    rule.span(),
                    "an enum without variants with fields cannot have a default show rule";
                    hint: "only the instances of variants with fields are content"
                );
            }
            if show.is_some() {
                bail!(rule.span(), "{what} can only have one default show rule");
            }
            let transform = rule.transform();
            let Value::Func(func) = transform.eval(vm)? else {
                bail!(
                    transform.span(),
                    "the default show rule of {what} must be a function";
                    hint: "try `show: it => ..`"
                );
            };
            show = Some(func);
            continue;
        }

        let value = expr.eval(vm)?;
        if vm.flow.is_some() {
            bail!(expr.span(), "control flow is not allowed in the body of {what}");
        }
        if !matches!(value, Value::None) {
            bail!(
                expr.span(),
                "the body of {what} can only define {}",
                if owner == (Owner::Enum { content: false }) {
                    "bindings"
                } else {
                    "bindings and a default show rule"
                };
                hint: "this expression produces a value of type {}", value.ty()
            );
        }
    }

    Ok(show)
}
