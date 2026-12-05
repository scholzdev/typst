use comemo::Track;
use ecow::{EcoString, EcoVec, eco_vec};
use rustc_hash::FxHashSet;
use typst::foundations::{AsOutput, Label, Styles, Type, Value, WorldBindingExt};
use typst::model::{BibliographyElem, FigureElem};
use typst::syntax::ast::AstNode;
use typst::syntax::{LinkedNode, Span, SyntaxKind, SyntaxNode, ast};
use typst_layout::PagedDocument;

use crate::{IdeWorld, named_items};

/// Try to determine a set of possible values for an expression.
pub fn analyze_expr(
    world: &dyn IdeWorld,
    node: &LinkedNode,
) -> EcoVec<(Value, Option<Styles>)> {
    let Some(expr) = node.cast::<ast::Expr>() else {
        return eco_vec![];
    };

    let val = match literal_value(expr) {
        Some(val) => val,
        None => {
            if node.kind() == SyntaxKind::Contextual
                && let Some(child) = node.children().next_back()
            {
                return analyze_expr(world, &child);
            }

            if let Some(parent) = node.parent()
                && matches!(
                    parent.kind(),
                    SyntaxKind::FieldAccess | SyntaxKind::MathFieldAccess
                )
                && node.index() > 0
            {
                return analyze_expr(world, parent);
            }

            return typst::trace::<PagedDocument>(world.upcast(), node.span());
        }
    };

    eco_vec![(val, None)]
}

/// The value of a literal expression, if it is one.
pub(crate) fn literal_value(expr: ast::Expr) -> Option<Value> {
    Some(match expr {
        ast::Expr::None(_) => Value::None,
        ast::Expr::Auto(_) => Value::Auto,
        ast::Expr::Bool(v) => Value::Bool(v.get()),
        ast::Expr::Int(v) if v.get().is_ok() => Value::Int(v.get().unwrap()),
        ast::Expr::Float(v) => Value::Float(v.get()),
        ast::Expr::Numeric(v) => Value::numeric(v.get()),
        ast::Expr::Str(v) => Value::Str(v.get().into()),
        _ => return None,
    })
}

/// Tries to determine a single value for an expression with tracing, falling
/// back to an imported or standard library definition, if applicable.
///
/// This gives us best-effort results in dead code.
pub fn analyze_expr_with_fallback(
    world: &dyn IdeWorld,
    node: &LinkedNode,
) -> Option<Value> {
    if let Some((value, _)) = analyze_expr(world, node).into_iter().next() {
        return Some(value);
    }
    analyze_static(world, node)
}

/// Determines the value of a name or a module path like `typen.punkt` without
/// tracing, from an imported or standard library definition. A name bound in
/// the code but not imported has no value this way.
pub fn analyze_static(world: &dyn IdeWorld, node: &LinkedNode) -> Option<Value> {
    let (name, field) = match node.cast::<ast::Expr>()? {
        ast::Expr::Ident(ident) => (ident, None),
        ast::Expr::FieldAccess(access) => match access.target() {
            ast::Expr::Ident(target) => (target, Some(access.field())),
            _ => return None,
        },
        _ => return None,
    };

    // A name bound in the code shadows the standard library. Only an imported
    // one has a value without tracing.
    let guard = world.silent_binding_guard();
    let value = match named_items(world, node.clone(), |item| {
        (item.name() == name.get()).then(|| item.value())
    }) {
        Some(value) => value?,
        None => crate::utils::globals(world, node)
            .get(&name)?
            .read(&guard)
            .ok()?
            .clone(),
    };

    match field {
        Some(field) => value.scope()?.get(&field)?.read(&guard).ok().cloned(),
        None => Some(value),
    }
}

/// Finds the `type` and `enum` declarations whose instance an
/// identifier holds, judging by syntax alone, so that it works in dead code.
///
/// That is the case for the first parameter of a function in the body of a
/// definition and for a parameter whose type hint names definitions, alone or
/// in a union, from this file or an imported one. Returns the spans of the
/// definitions.
pub fn analyze_instance_types(world: &dyn IdeWorld, node: &LinkedNode) -> Vec<Span> {
    let Some(param) = declaring_param_of(world, node) else { return vec![] };
    match param.cast::<ast::Param>().and_then(ast::Param::hint) {
        Some(hint) => union_alternatives(hint)
            .into_iter()
            .filter_map(|alt| definition(world, &param.find(alt.span())?))
            .map(|def| def.span())
            .collect(),
        None => enclosing_type_def(&param)
            .or_else(|| show_rule_def(world, &param))
            .into_iter()
            .collect(),
    }
}

/// Finds the built-in types that the type hint of the parameter an
/// identifier names lists, alone or in a union, like `int` in `x: int?`.
pub fn analyze_hint_types(world: &dyn IdeWorld, node: &LinkedNode) -> Vec<Type> {
    let Some(param) = declaring_param_of(world, node) else { return vec![] };
    let Some(hint) = param.cast::<ast::Param>().and_then(ast::Param::hint) else {
        return vec![];
    };
    union_alternatives(hint)
        .into_iter()
        .filter_map(|alt| {
            match analyze_expr_with_fallback(world, &param.find(alt.span())?) {
                Some(Value::Type(ty)) => Some(ty),
                _ => None,
            }
        })
        .collect()
}

/// Whether an identifier names the error that a `catch` binds.
pub fn is_caught_error(world: &dyn IdeWorld, node: &LinkedNode) -> bool {
    let Some(ident) = node.cast::<ast::Ident>() else { return false };
    let Some(decl) = declaration(world, node, ident.get()) else { return false };
    decl.parent()
        .and_then(|parent| parent.cast::<ast::TryExpr>())
        .and_then(ast::TryExpr::binding)
        .is_some_and(|binding| binding.span() == decl.span())
}

/// The parameter that declares the identifier `node`, if any.
fn declaring_param_of<'a>(
    world: &dyn IdeWorld,
    node: &LinkedNode<'a>,
) -> Option<LinkedNode<'a>> {
    let ident = node.cast::<ast::Ident>()?;
    declaring_param(&declaration(world, node, ident.get())?)
}

/// The type or enum definition in whose body a function takes `param` as its
/// first parameter.
fn enclosing_type_def(param: &LinkedNode) -> Option<Span> {
    let params = param.parent()?;
    if params.cast::<ast::Params>()?.children().next()?.span() != param.span() {
        return None;
    }

    let closure = params.parent().filter(|node| node.is::<ast::Closure>())?;
    let binding = closure.parent().filter(|node| node.is::<ast::LetBinding>())?;
    let block = binding.parent()?.parent()?;
    let def = block.parent()?;
    (definition_body(def.get())?.span() == block.span()).then(|| def.span())
}

/// The definition whose instances a show rule transforms with the function
/// that takes `param`: the definition named by the selector, like `point` in
/// `show point: it => ..` or `show point.where(..): ..`, or, without a
/// selector, the definition whose body holds the show rule.
fn show_rule_def(world: &dyn IdeWorld, param: &LinkedNode) -> Option<Span> {
    let closure = param.parent()?.parent().filter(|node| node.is::<ast::Closure>())?;
    let show = closure.parent()?;
    let rule = show.cast::<ast::ShowRule>()?;
    if rule.transform().span() != closure.span() {
        return None;
    }

    let Some(mut selector) = rule.selector() else {
        let block = show.parent()?.parent()?;
        let def = block.parent()?;
        return (definition_body(def.get())?.span() == block.span()).then(|| def.span());
    };
    if let ast::Expr::FuncCall(call) = selector
        && let ast::Expr::FieldAccess(access) = call.callee()
        && access.field().get() == "where"
    {
        selector = access.target();
    }
    definition(world, &show.find(selector.span())?).map(|def| def.span())
}

/// The `type` or `enum` declaration that `def` belongs to: the enum of
/// a variant, else `def` itself.
pub fn owning_definition<'a>(def: &LinkedNode<'a>) -> LinkedNode<'a> {
    match def.parent().and_then(LinkedNode::parent) {
        Some(enum_) if def.is::<ast::EnumVariant>() => enum_.clone(),
        _ => def.clone(),
    }
}

/// The body of a `type` or `enum` declaration.
pub fn definition_body(def: &SyntaxNode) -> Option<ast::CodeBlock<'_>> {
    match def.cast::<ast::TypeDef>() {
        Some(def) => def.body(),
        None => def.cast::<ast::EnumDef>()?.body(),
    }
}

/// The alternatives of a type hint that may be a union, like `(a | none) | b`
/// or `a?`. The `none` of an optional type is left out.
fn union_alternatives(expr: ast::Expr) -> Vec<ast::Expr> {
    match expr {
        ast::Expr::Parenthesized(paren) => union_alternatives(paren.expr()),
        ast::Expr::OptionalType(optional) => union_alternatives(optional.ty()),
        ast::Expr::Binary(binary) if binary.op() == ast::BinOp::Union => {
            let mut alternatives = union_alternatives(binary.lhs());
            alternatives.extend(union_alternatives(binary.rhs()));
            alternatives
        }
        expr => vec![expr],
    }
}

/// The `type` or `enum` declaration that a name or a module path like
/// `typen.punkt` refers to, if it refers to one, or the variant with fields
/// that a path like `form.kreis` refers to.
pub fn definition(world: &dyn IdeWorld, node: &LinkedNode) -> Option<SyntaxNode> {
    let name = match node.cast::<ast::Expr>()? {
        ast::Expr::Ident(ident) => named_items(world, node.clone(), |item| {
            (item.name() == ident.get()).then(|| item.span())
        })?,
        ast::Expr::FieldAccess(access)
            if let Some(enum_) =
                definition(world, &node.find(access.target().span())?)
                && let Some(def) = enum_.cast::<ast::EnumDef>() =>
        {
            let variant = def.variants().children().find(|v| {
                v.name().get() == access.field().get() && v.params().is_some()
            })?;
            return Some(variant.to_untyped().clone());
        }
        ast::Expr::FieldAccess(access) => {
            let module = binding_value(world, &node.find(access.target().span())?)?;
            module.scope()?.get(&access.field())?.span()
        }
        _ => return None,
    };

    // The binding of a type is its name in the definition, in whichever file.
    let source = world.source(name.id()?).ok()?;
    let name = LinkedNode::new(source.root()).find(name)?;
    let def = name.parent()?;
    let def_name = match def.cast::<ast::TypeDef>() {
        Some(def) => def.name(),
        None => def.cast::<ast::EnumDef>()?.name(),
    };
    (def_name.span() == name.span()).then(|| def.get().clone())
}

/// The value of the binding that a name or a module path refers to, which is
/// known without tracing only for imports.
fn binding_value(world: &dyn IdeWorld, node: &LinkedNode) -> Option<Value> {
    match node.cast::<ast::Expr>()? {
        ast::Expr::Ident(ident) => named_items(world, node.clone(), |item| {
            (item.name() == ident.get()).then(|| item.value())
        })?,
        ast::Expr::FieldAccess(access) => {
            let target = binding_value(world, &node.find(access.target().span())?)?;
            let binding = target.scope()?.get(&access.field())?;
            binding.read(world.silent_binding_guard()).ok().cloned()
        }
        _ => None,
    }
}

/// Finds the node that declares the name visible at `node`, if it is in the
/// same file.
pub fn declaration<'a>(
    world: &dyn IdeWorld,
    node: &LinkedNode<'a>,
    name: &EcoString,
) -> Option<LinkedNode<'a>> {
    let span = named_items(world, node.clone(), |item| {
        (item.name() == name).then(|| item.span())
    })?;
    let mut root = node.clone();
    while let Some(parent) = root.parent().cloned() {
        root = parent;
    }
    root.find(span)
}

/// The parameter that declares an identifier directly, if any.
fn declaring_param<'a>(decl: &LinkedNode<'a>) -> Option<LinkedNode<'a>> {
    let param = if decl.parent_kind() == Some(SyntaxKind::Params) {
        decl.clone()
    } else {
        decl.parent()?.clone()
    };
    (param.parent_kind() == Some(SyntaxKind::Params)).then_some(param)
}

/// Tries to load a module from the given `source` node.
pub fn analyze_import(world: &dyn IdeWorld, source: &LinkedNode) -> Option<Value> {
    // Use span in the node for resolving imports with relative paths.
    let source_span = source.span();
    let (source, _) = analyze_expr(world, source).into_iter().next()?;
    if source.scope().is_some() {
        return Some(source);
    }

    let Value::Str(path) = source else { return None };

    crate::utils::with_engine(world, |engine| {
        typst_eval::import(engine, &path, source_span).ok().map(Value::Module)
    })
}

/// Find all labels and details for them.
///
/// Returns:
/// - All labels and descriptions for them, if available
/// - A split offset: All labels before this offset belong to nodes, all after
///   belong to a bibliography.
///
/// Note: When multiple labels in the document have the same identifier,
/// this only returns the first one.
pub fn analyze_labels(output: impl AsOutput) -> (Vec<(Label, Option<EcoString>)>, usize) {
    let introspector = output.as_output().introspector();

    let mut output = vec![];
    let mut seen_labels = FxHashSet::default();

    // Labels in the document.
    for elem in introspector.query_labelled() {
        let Some(label) = elem.label() else { continue };
        if !seen_labels.insert(label) {
            continue;
        }

        let details = elem
            .to_packed::<FigureElem>()
            .and_then(|figure| match figure.caption.as_option() {
                Some(Some(caption)) => Some(caption.pack_ref()),
                _ => None,
            })
            .unwrap_or(&elem)
            .get_by_name("body")
            .ok()
            .and_then(|field| match field {
                Value::Content(content) => Some(content),
                _ => None,
            })
            .as_ref()
            .unwrap_or(&elem)
            .plain_text();
        output.push((label, Some(details)));
    }

    let split = output.len();

    // Bibliography keys.
    output.extend(BibliographyElem::keys(introspector.track()));

    (output, split)
}
