use std::cell::RefCell;

use ecow::{EcoString, EcoVec};
use typst_library::diag::{At, SourceResult, bail};
use typst_library::foundations::{
    Capturer, CustomBody, CustomField, CustomType, CustomTypeDef, EnumType, EnumTypeDef,
    EnumVariantDef, Func, Pattern, Scope, Type, Value, custom_field_id,
};
use typst_syntax::SyntaxNode;
use typst_syntax::ast::{self, AstNode};

use crate::binding::check_private;
use crate::{CapturesVisitor, Eval, Vm};

/// The types and enums that a block declares. They are created before the
/// code that refers to them runs, so that code above a declaration can refer
/// to it, as can the declaration itself and the others. Their fields and
/// bodies are evaluated where the declarations are.
///
/// A type is identified by its definition and what it captures, and an
/// identical one from an earlier compilation is reused with its body. So a
/// type must capture every value its fields and body use: it is not created
/// before the statements of its block that bind one of the names it uses, but
/// right after the last of them. Declarations that refer to each other are
/// created together.
///
/// A declaration is identified by its syntax node, not its span: code from
/// `eval` has the same detached span everywhere.
#[derive(Default)]
pub(crate) struct Declared<'a>(RefCell<Vec<Group<'a>>>);

/// Declarations that refer to each other, directly or through others.
struct Group<'a> {
    /// The declarations, in the order of the block.
    decls: Vec<ast::Expr<'a>>,
    /// The statement after which the group is created, if any.
    after: Option<&'a SyntaxNode>,
    /// The types of the declarations, once created.
    types: Option<Vec<Type>>,
}

impl<'a> Declared<'a> {
    /// Finds the types and enums declared among the expressions of a block and
    /// creates those that use no name the block binds.
    pub fn new(vm: &mut Vm, exprs: impl Iterator<Item = ast::Expr<'a>>) -> Self {
        let exprs: Vec<_> = exprs.collect();
        let decls: Vec<_> = exprs
            .iter()
            .enumerate()
            .filter(|(_, expr)| {
                matches!(expr, ast::Expr::TypeDef(_) | ast::Expr::EnumDef(_))
            })
            .map(|(i, expr)| (i, *expr, free_names(expr.to_untyped())))
            .collect();
        if decls.is_empty() {
            return Self::default();
        }

        // Join a declaration with a later one it names, since that one must
        // exist before it is declared, and so with every declaration of a
        // cycle. One that only names earlier declarations waits for them.
        let mut group_of: Vec<usize> = (0..decls.len()).collect();
        fn root(group_of: &mut [usize], i: usize) -> usize {
            let parent = group_of[i];
            if parent == i {
                i
            } else {
                group_of[i] = root(group_of, parent);
                group_of[i]
            }
        }
        for (i, (_, _, free)) in decls.iter().enumerate() {
            for (k, (_, decl, _)) in decls.iter().enumerate().skip(i + 1) {
                if free.contains(decl_name(*decl).get()) {
                    let (a, b) = (root(&mut group_of, i), root(&mut group_of, k));
                    group_of[a] = b;
                }
            }
        }
        let roots: Vec<_> = (0..decls.len()).map(|i| root(&mut group_of, i)).collect();

        let mut groups: Vec<Group> = vec![];
        let mut afters: Vec<Option<usize>> = vec![];
        let mut index: Vec<Option<usize>> = vec![None; decls.len()];
        for (i, (at, decl, free)) in decls.iter().enumerate() {
            let g = *index[roots[i]].get_or_insert_with(|| {
                groups.push(Group { decls: vec![], after: None, types: None });
                afters.push(None);
                groups.len() - 1
            });
            groups[g].decls.push(*decl);

            // The last statement above the declaration, outside its group,
            // that binds a name it uses.
            let in_group = |expr: &ast::Expr| {
                decls.iter().zip(&roots).any(|((_, d, _), r)| {
                    *r == roots[i] && std::ptr::eq(d.to_untyped(), expr.to_untyped())
                })
            };
            let binder = exprs[..*at].iter().rposition(|expr| {
                !in_group(expr)
                    && match bound_names(*expr) {
                        Some(names) => names.iter().any(|name| free.contains(name)),
                        None => true,
                    }
            });
            // A function is complete only once the functions defined right
            // after it, which it may call, are defined too.
            let binder = binder.map(|mut j| {
                while let Some(next) = exprs[j + 1..*at]
                    .iter()
                    .position(|e| {
                        !matches!(e, ast::Expr::Space(_) | ast::Expr::Parbreak(_))
                    })
                    .map(|k| j + 1 + k)
                    && is_function(exprs[j])
                    && is_function(exprs[next])
                {
                    j = next;
                }
                j
            });
            if binder > afters[g] {
                afters[g] = binder;
            }
        }
        for (group, after) in groups.iter_mut().zip(afters) {
            group.after = after.map(|j| exprs[j].to_untyped());
        }

        let start: Vec<_> =
            (0..groups.len()).filter(|&g| groups[g].after.is_none()).collect();
        let declared = Self(RefCell::new(groups));
        for g in start {
            declared.create(vm, g);
        }
        declared
    }

    /// Notes that a statement of the block was evaluated, and creates the
    /// groups that wait for it.
    pub fn evaluated(&self, vm: &mut Vm, expr: ast::Expr) {
        let ready: Vec<_> = self
            .0
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, group)| {
                group.types.is_none()
                    && group
                        .after
                        .is_some_and(|after| std::ptr::eq(after, expr.to_untyped()))
            })
            .map(|(g, _)| g)
            .collect();
        for g in ready {
            self.create(vm, g);
        }
    }

    /// Creates and defines the types of a group.
    fn create(&self, vm: &mut Vm, g: usize) {
        let mut groups = self.0.borrow_mut();
        let group = &mut groups[g];
        if group.types.is_some() {
            return;
        }
        let captured: Vec<_> = group
            .decls
            .iter()
            .map(|decl| captures(vm, decl.to_untyped()))
            .collect();
        let nodes: Vec<_> = group.decls.iter().map(|decl| decl.to_untyped()).collect();
        let hash = typst_utils::hash128(&(nodes, &captured));

        let mut types = Vec::with_capacity(group.decls.len());
        for (decl, captured) in group.decls.iter().zip(captured) {
            let (name, ty) = create(*decl, captured, hash);
            vm.define(name, ty.clone());
            types.push(ty);
        }
        group.types = Some(types);
    }

    /// Evaluates a type or enum declaration of the block.
    pub fn eval(&self, vm: &mut Vm, expr: ast::Expr) -> SourceResult<Value> {
        let found = self.0.borrow().iter().enumerate().find_map(|(g, group)| {
            let i = group
                .decls
                .iter()
                .position(|decl| std::ptr::eq(decl.to_untyped(), expr.to_untyped()))?;
            Some((g, i))
        });
        let declared = found.map(|(g, i)| {
            // shortcut: a group whose last binder lies between two of its
            // declarations is created at the first of them and misses that
            // binder's value; split such groups if it ever matters.
            self.create(vm, g);
            self.0.borrow()[g].types.as_ref().unwrap()[i].clone()
        });
        eval_declaration(vm, expr, declared.as_ref())?;
        Ok(Value::None)
    }
}

/// The name of a type or enum declaration.
fn decl_name(decl: ast::Expr) -> ast::Ident {
    match decl {
        ast::Expr::TypeDef(def) => def.name(),
        ast::Expr::EnumDef(def) => def.name(),
        _ => unreachable!(),
    }
}

/// The names a declaration uses but does not bind itself.
fn free_names(node: &SyntaxNode) -> Vec<EcoString> {
    let mut visitor = CapturesVisitor::new(None, Capturer::Function);
    visitor.visit(node);
    visitor.finish().iter().map(|(name, _)| name.clone()).collect()
}

/// The names a statement of a block binds for the statements after it, or
/// `None` if it may bind any name, like a wildcard import.
fn bound_names(expr: ast::Expr) -> Option<Vec<EcoString>> {
    Some(match expr {
        ast::Expr::LetBinding(binding) => binding
            .kind()
            .bindings()
            .iter()
            .map(|ident| ident.get().clone())
            .collect(),
        ast::Expr::ModuleImport(import) => {
            let mut names: Vec<_> =
                import.new_name().map(|n| n.get().clone()).into_iter().collect();
            match import.imports() {
                Some(ast::Imports::Wildcard) => return None,
                Some(ast::Imports::Items(items)) => {
                    names
                        .extend(items.iter().map(|item| item.bound_name().get().clone()));
                }
                None if names.is_empty() => names.push(import.bare_name().ok()?),
                None => {}
            }
            names
        }
        ast::Expr::TypeDef(_) | ast::Expr::EnumDef(_) => {
            vec![decl_name(expr).get().clone()]
        }
        _ => vec![],
    })
}

/// Whether a statement defines a function, like `let f(x) = x`.
fn is_function(expr: ast::Expr) -> bool {
    matches!(expr, ast::Expr::LetBinding(binding) if matches!(binding.kind(), ast::LetBindingKind::Closure(_)))
}

impl Eval for ast::TypeDef<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        Declared::default().eval(vm, ast::Expr::TypeDef(self))
    }
}

impl Eval for ast::EnumDef<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        Declared::default().eval(vm, ast::Expr::EnumDef(self))
    }
}

/// Creates the type or enum of a declaration, without its fields and body.
fn create(decl: ast::Expr<'_>, captured: Scope, group: u128) -> (ast::Ident<'_>, Type) {
    match decl {
        ast::Expr::TypeDef(def) => {
            let ty = CustomType::new(CustomTypeDef {
                name: def.name().get().clone(),
                node: def.to_untyped().clone(),
                captured,
                group,
                owner: None,
                record: def.is_record(),
            });
            (def.name(), Type::from(ty))
        }
        ast::Expr::EnumDef(def) => {
            let variants = def
                .variants()
                .children()
                .map(|variant| EnumVariantDef {
                    name: variant.name().get().clone(),
                    has_fields: variant.params().is_some(),
                    node: variant.to_untyped().clone(),
                })
                .collect();
            let ty = EnumType::new(EnumTypeDef {
                name: def.name().get().clone(),
                variants,
                node: def.to_untyped().clone(),
                captured,
                group,
            });
            (def.name(), Type::from(ty))
        }
        _ => unreachable!(),
    }
}

/// Evaluates a type or enum declaration and binds the type to its name. Uses
/// the type that the declaring block created, if any.
fn eval_declaration(
    vm: &mut Vm,
    decl: ast::Expr,
    declared: Option<&Type>,
) -> SourceResult<()> {
    let (name, private) = match decl {
        ast::Expr::TypeDef(def) => (def.name(), def.private()),
        ast::Expr::EnumDef(def) => (def.name(), def.private()),
        _ => unreachable!(),
    };
    if private {
        check_private(vm, decl.to_untyped())?;
    }

    let ty = match declared {
        Some(ty) => ty.clone(),
        None => {
            let captured = captures(vm, decl.to_untyped());
            let group = typst_utils::hash128(&(decl.to_untyped(), &captured));
            let ty = create(decl, captured, group).1;
            vm.define(name, ty.clone());
            ty
        }
    };

    match decl {
        ast::Expr::TypeDef(def) => eval_type_def(vm, def, ty.to_custom().unwrap())?,
        ast::Expr::EnumDef(def) => eval_enum_def(vm, def, ty.to_enum().unwrap())?,
        _ => unreachable!(),
    }

    vm.define(name, ty);
    if private && let Some(binding) = vm.scopes.top.get_mut(&name) {
        binding.make_private();
    }
    Ok(())
}

/// Evaluates the fields and the body of a type declaration.
fn eval_type_def(vm: &mut Vm, def: ast::TypeDef, ty: &CustomType) -> SourceResult<()> {
    let name = def.name();
    ty.set_fields(eval_fields(vm, def.params())?);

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
    Ok(())
}

/// Evaluates the fields of the variants and the body of an enum declaration.
fn eval_enum_def(vm: &mut Vm, def: ast::EnumDef, ty: &EnumType) -> SourceResult<()> {
    let name = def.name();
    for (index, variant) in def.variants().children().enumerate() {
        match variant.params() {
            Some(params) if params.children().next().is_none() => bail!(
                params.span(),
                "a variant with fields must have at least one field";
                hint: "write the variant without parentheses: `{}`",
                variant.name().get()
            ),
            Some(params) => {
                let fields = eval_fields(vm, params)?;
                if let Some(custom) = ty.variant_type(index) {
                    custom.set_fields(fields);
                }
            }
            None => {}
        }
    }
    if ty.variants().is_empty() {
        bail!(def.variants().span(), "an enum must have at least one variant");
    }

    let owner = Owner::Enum { content: ty.variant_types().next().is_some() };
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
    Ok(())
}

/// The values a type or enum declaration captures from outer scopes.
fn captures(vm: &Vm, node: &SyntaxNode) -> Scope {
    let mut visitor = CapturesVisitor::new(Some(&vm.scopes), Capturer::Function);
    visitor.visit(node);
    visitor.finish()
}

/// Evaluates the fields of a type from its parameter list.
fn eval_fields(vm: &mut Vm, params: ast::Params) -> SourceResult<EcoVec<CustomField>> {
    let mut fields = EcoVec::new();
    for param in params.children() {
        let (ident, default, optional, positional) = match param {
            ast::Param::Pos(pattern) => {
                let (pattern, optional, positional) = match pattern {
                    ast::Pattern::Typed(typed) => {
                        (typed.pattern(), typed.optional(), !typed.named())
                    }
                    pattern => (pattern, false, true),
                };
                let ast::Pattern::Normal(ast::Expr::Ident(ident)) = pattern else {
                    bail!(pattern.span(), "expected a field name");
                };
                (ident, None, optional, positional)
            }
            ast::Param::Named(named) => (named.name(), Some(named.expr()), false, false),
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
            // A named field with an optional type, like `note: str?`, defaults
            // to `none`.
            None if optional && !positional => Some(Value::None),
            None => None,
        };

        if custom_field_id(fields.len()).is_none() {
            bail!(param.span(), "a type can have at most {} fields", fields.len());
        }

        fields.push(CustomField {
            name: ident.get().clone(),
            hint,
            default,
            optional: optional && positional,
            positional,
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
