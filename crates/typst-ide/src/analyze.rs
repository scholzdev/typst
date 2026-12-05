use comemo::Track;
use ecow::{EcoString, EcoVec, eco_vec};
use rustc_hash::FxHashSet;
use typst::foundations::{AsOutput, Label, Styles, Value, WorldBindingExt};
use typst::model::{BibliographyElem, FigureElem};
use typst::syntax::ast::AstNode;
use typst::syntax::{LinkedNode, SyntaxKind, ast};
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

    let val = match expr {
        ast::Expr::None(_) => Value::None,
        ast::Expr::Auto(_) => Value::Auto,
        ast::Expr::Bool(v) => Value::Bool(v.get()),
        ast::Expr::Int(v) if v.get().is_ok() => Value::Int(v.get().unwrap()),
        ast::Expr::Float(v) => Value::Float(v.get()),
        ast::Expr::Numeric(v) => Value::numeric(v.get()),
        ast::Expr::Str(v) => Value::Str(v.get().into()),
        _ => {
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

/// Finds the `let type` definition whose instance an identifier holds, judging
/// by syntax alone, so that it works in dead code.
///
/// That is the case for the first parameter of a function in the body of a
/// type definition and for a parameter whose type hint names a type definition.
/// Returns the definition's node.
pub fn analyze_instance_type<'a>(
    world: &dyn IdeWorld,
    node: &LinkedNode<'a>,
) -> Option<LinkedNode<'a>> {
    let ident = node.cast::<ast::Ident>()?;
    let param = declaring_param(&declaration(world, node, ident.get())?)?;

    if let Some(hint) = param.cast::<ast::Param>()?.hint() {
        let ast::Expr::Ident(name) = hint else { return None };
        let decl = declaration(world, &param.find(name.span())?, name.get())?;
        let def = decl.parent()?;
        return (def.cast::<ast::TypeDef>()?.name().span() == decl.span())
            .then(|| def.clone());
    }

    let params = param.parent()?;
    if params.cast::<ast::Params>()?.children().next()?.span() != param.span() {
        return None;
    }

    let closure = params.parent().filter(|node| node.is::<ast::Closure>())?;
    let binding = closure.parent().filter(|node| node.is::<ast::LetBinding>())?;
    let block = binding.parent()?.parent()?;
    let def = block.parent()?;
    (def.cast::<ast::TypeDef>()?.body()?.span() == block.span()).then(|| def.clone())
}

/// Finds the node that declares the name visible at `node`, if it is in the
/// same file.
fn declaration<'a>(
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
