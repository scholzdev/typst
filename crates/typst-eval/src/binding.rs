use ecow::{EcoVec, eco_format, eco_vec};
use rustc_hash::FxHashSet;
use typst_library::diag::{
    At, HintedString, SourceDiagnostic, SourceResult, bail, error,
};
use typst_library::foundations::{
    Array, Content, CustomElem, CustomType, Dict, Element, FieldAccessError, Pattern,
    Repr, Value, custom_field_id, ops, repr,
};
use typst_syntax::ast::{self, AstNode};

use crate::{Access, Eval, Vm};

impl Eval for ast::LetBinding<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        if self.private() {
            eval_private_let(vm, self)?;
        } else {
            eval_let(vm, self)?;
        }
        Ok(Value::None)
    }
}

/// Evaluates a let binding, defining its names in the current scope.
fn eval_let(vm: &mut Vm, binding: ast::LetBinding) -> SourceResult<()> {
    let value = match binding.init() {
        Some(expr) => expr.eval(vm)?,
        None => Value::None,
    };
    if vm.flow.is_some() {
        return Ok(());
    }

    match binding.kind() {
        ast::LetBindingKind::Normal(ast::Pattern::Typed(typed)) => {
            let pattern = eval_hint(vm, typed.hint())?;
            let span = binding.init().map_or(typed.span(), |init| init.span());
            let value = pattern.cast(value, vm.context.styles().ok()).at(span)?;
            destructure(vm, typed.pattern(), value)?;
        }
        ast::LetBindingKind::Normal(pattern) => destructure(vm, pattern, value)?,
        ast::LetBindingKind::Closure(ident) => vm.define(ident, value),
    }

    Ok(())
}

/// Evaluates a `private let` binding, which hides the names it defines from
/// files that import the current one.
#[inline(never)]
fn eval_private_let(vm: &mut Vm, binding: ast::LetBinding) -> SourceResult<()> {
    check_private(vm, binding.to_untyped())?;
    eval_let(vm, binding)?;
    for name in binding.kind().bindings() {
        if let Some(binding) = vm.scopes.top.get_mut(&name) {
            binding.make_private();
        }
    }
    Ok(())
}

/// Fails if a binding or declaration that starts with `private` is not at the
/// top level of a file.
pub(crate) fn check_private(
    vm: &Vm,
    node: &typst_syntax::SyntaxNode,
) -> SourceResult<()> {
    if vm.in_function || !vm.scopes.scopes.is_empty() {
        let keyword = node.children().next().unwrap();
        bail!(
            keyword.span(), "`private` is only allowed at the top level of a file";
            hint: "bindings in blocks and functions are never visible to other files";
        );
    }
    Ok(())
}

impl Eval for ast::DestructAssignment<'_> {
    type Output = Value;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let value = self.value().eval(vm)?;
        let matched = match_pattern(vm, self.pattern(), value, Leaves::Targets)?;
        for (expr, value) in matched.bindings()? {
            *expr.access(vm)? = value;
        }
        Ok(Value::None)
    }
}

/// Evaluates the expression after `is` into a pattern.
fn eval_hint(vm: &mut Vm, hint: ast::Expr) -> SourceResult<Pattern> {
    Pattern::new(hint.eval(vm)?).at(hint.span())
}

/// Destructures a value into a pattern.
pub(crate) fn destructure(
    vm: &mut Vm,
    pattern: ast::Pattern,
    value: Value,
) -> SourceResult<()> {
    let matched = match_pattern(vm, pattern, value, Leaves::Targets)?;
    define(vm, matched.bindings()?)
}

/// Defines the bindings of a matched pattern in the current scope.
pub(crate) fn define(vm: &mut Vm, bindings: Bindings) -> SourceResult<()> {
    for (expr, value) in bindings {
        match expr {
            ast::Expr::Ident(ident) => vm.define(ident, value),
            _ => bail!(expr.span(), "cannot assign to this expression"),
        }
    }
    Ok(())
}

/// The targets a matched pattern assigns to, in pattern order.
pub(crate) type Bindings<'a> = Vec<(ast::Expr<'a>, Value)>;

/// The outcome of matching a value against a pattern.
pub(crate) enum Matched<'a> {
    Yes(Bindings<'a>),
    /// The value does not fit the pattern. Holds the error that `let` and
    /// destructuring assignment report for it.
    No(SourceDiagnostic),
}

/// What a pattern leaf other than an identifier stands for.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(crate) enum Leaves {
    /// An expression to bind or assign to, as in `let` and destructuring
    /// assignment.
    Targets,
    /// A literal the value must equal, as in a match arm.
    Literals,
}

/// Whether a value fits a pattern, and if not, the error describing why.
type Fit = Result<(), SourceDiagnostic>;

impl<'a> Matched<'a> {
    /// The bindings, or the mismatch as an error.
    fn bindings(self) -> SourceResult<Bindings<'a>> {
        match self {
            Self::Yes(bindings) => Ok(bindings),
            Self::No(diag) => Err(eco_vec![diag]),
        }
    }
}

/// Matches a value against a pattern without binding anything, so that a
/// mismatch leaves no partial bindings behind. Fails only if evaluating a
/// literal fails.
pub(crate) fn match_pattern<'a>(
    vm: &mut Vm,
    pattern: ast::Pattern<'a>,
    value: Value,
    leaves: Leaves,
) -> SourceResult<Matched<'a>> {
    let mut bindings = Bindings::new();
    Ok(match collect(vm, pattern, value, leaves, &mut bindings)? {
        Ok(()) => Matched::Yes(bindings),
        Err(diag) => Matched::No(diag),
    })
}

/// Collects the bindings of `pattern` into `out`, stopping at the first part
/// of `value` that does not fit.
fn collect<'a>(
    vm: &mut Vm,
    pattern: ast::Pattern<'a>,
    value: Value,
    leaves: Leaves,
    out: &mut Bindings<'a>,
) -> SourceResult<Fit> {
    match pattern {
        ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
            out.push((ast::Expr::Ident(ident), value));
        }
        ast::Pattern::Normal(expr) => match leaves {
            Leaves::Targets => out.push((expr, value)),
            Leaves::Literals => {
                if !ops::equal(&value, &expr.eval(vm)?) {
                    return Ok(Err(error!(expr.span(), "value does not match")));
                }
            }
        },
        ast::Pattern::Placeholder(_) => {}
        ast::Pattern::Parenthesized(parenthesized) => {
            return collect(vm, parenthesized.pattern(), value, leaves, out);
        }
        ast::Pattern::Destructuring(destruct) => {
            return match value {
                Value::Array(value) => collect_array(vm, destruct, value, leaves, out),
                Value::Dict(value) => collect_dict(vm, destruct, value, leaves, out),
                _ => Ok(Err(error!(pattern.span(), "cannot destructure {}", value.ty()))),
            };
        }
        ast::Pattern::Typed(typed) => {
            let pattern = eval_hint(vm, typed.hint())?;
            let styles = vm.context.styles().ok();
            let value = match leaves {
                Leaves::Targets => pattern.cast(value, styles).at(typed.span())?,
                Leaves::Literals if pattern.test(&value, styles) => value,
                Leaves::Literals => {
                    return Ok(Err(error!(typed.span(), "value does not match")));
                }
            };
            return collect(vm, typed.pattern(), value, leaves, out);
        }
        ast::Pattern::Or(or) => {
            let start = out.len();
            let mut fit = Ok(());
            for alternative in or.alternatives() {
                out.truncate(start);
                fit = collect(vm, alternative, value.clone(), leaves, out)?;
                if fit.is_ok() {
                    break;
                }
            }
            return Ok(fit);
        }
        ast::Pattern::Constructor(constructor) => {
            return collect_constructor(vm, constructor, value, leaves, out);
        }
        ast::Pattern::Range(range) => return collect_range(vm, range, &value),
    }
    Ok(Ok(()))
}

/// Tests a value against an inclusive range pattern like `1..=3`. A value that
/// cannot be ordered against the bounds does not fit.
#[inline(never)]
fn collect_range(
    vm: &mut Vm,
    range: ast::RangePattern,
    value: &Value,
) -> SourceResult<Fit> {
    let start = range.start().eval(vm)?;
    let end = range.end().eval(vm)?;
    let fits = ops::compare(&start, value).is_ok_and(|ord| ord.is_le())
        && ops::compare(value, &end).is_ok_and(|ord| ord.is_le());
    Ok(if fits { Ok(()) } else { Err(error!(range.span(), "value does not match")) })
}

/// Collects the bindings of a constructor pattern like `form.circle(r)`. A
/// value fits if it is an instance of the pattern's type whose fields fit the
/// patterns for them.
///
/// Settable fields that the instance does not have yet are resolved from the
/// context's styles, like in a `where` selector.
#[inline(never)]
fn collect_constructor<'a>(
    vm: &mut Vm,
    pattern: ast::ConstructorPattern<'a>,
    value: Value,
    leaves: Leaves,
    out: &mut Bindings<'a>,
) -> SourceResult<Fit> {
    let path = pattern.path();
    let ty = match &path.eval(vm)? {
        Value::Type(ty) if let Some(custom) = ty.to_custom() => custom.clone(),
        Value::Func(func) if let Some(elem) = func.to_element() => {
            return collect_element(vm, pattern, elem, value, leaves, out);
        }
        other => return Err(not_a_constructor(path, other)),
    };
    let (items, sink) = constructor_items(&ty, pattern.fields())?;

    let styles = vm.context.styles().ok();
    let field = match &value {
        Value::Content(content)
            if let Some(elem) = content.to_packed::<CustomElem>()
                && elem.ty == ty =>
        {
            let ty = &ty;
            Box::new(move |index: usize, span| {
                let name = &ty.fields()[index].name;
                elem.get(custom_field_id(index).unwrap(), styles)
                    .map_err(|err| unknown_field(err, content, name))
                    .at(span)
            })
                as Box<dyn Fn(usize, typst_syntax::Span) -> SourceResult<Value>>
        }
        Value::Record(record) if record.ty == ty => Box::new(move |index: usize, _| {
            SourceResult::Ok(record.values[index].clone())
        }),
        _ => return Ok(Err(error!(pattern.span(), "value does not match"))),
    };

    for &(index, item) in &items {
        if matches!(item, ast::Pattern::Placeholder(_)) {
            continue;
        }
        let v = field(index, item.span())?;
        if let Err(diag) = collect(vm, item, v, leaves, out)? {
            return Ok(Err(diag));
        }
    }

    if let Some(expr) = sink.and_then(ast::Spread::sink_expr) {
        let mut rest = Dict::new();
        for (index, f) in ty.fields().iter().enumerate() {
            if !items.iter().any(|&(i, _)| i == index) {
                rest.insert(f.name.clone().into(), field(index, expr.span())?);
            }
        }
        out.push((expr, Value::Dict(rest)));
    }

    Ok(Ok(()))
}

/// Collects the bindings of a constructor pattern for a native element, like
/// `heading(level: 1, body: b)`. A value fits if it is content of that element
/// whose fields fit the named patterns. Fields without a pattern are ignored,
/// and content that lacks a listed field does not fit.
#[inline(never)]
fn collect_element<'a>(
    vm: &mut Vm,
    pattern: ast::ConstructorPattern<'a>,
    elem: Element,
    value: Value,
    leaves: Leaves,
    out: &mut Bindings<'a>,
) -> SourceResult<Fit> {
    let mut items = Vec::new();
    for item in pattern.fields().items() {
        match item {
            ast::DestructuringItem::Named(named) => {
                let name = named.name();
                if name.as_str() != "label" && elem.field_id(&name).is_none() {
                    bail!(
                        name.span(), "{} does not have field `{}`", elem.name(), name.get();
                        hint: "see the documentation of `{}` for its fields", elem.name()
                    );
                }
                items.push((name, named.pattern()));
            }
            ast::DestructuringItem::Pattern(pattern) => bail!(
                pattern.span(), "an element pattern only has named fields";
                hint: "write `{}(field: pattern)` instead", elem.name()
            ),
            ast::DestructuringItem::Spread(spread) if spread.sink_expr().is_some() => {
                bail!(spread.span(), "cannot bind the remaining fields of an element")
            }
            ast::DestructuringItem::Spread(_) => {}
        }
    }

    let content = match &value {
        Value::Content(content) if content.elem() == elem => content,
        _ => return Ok(Err(error!(pattern.span(), "value does not match"))),
    };

    let styles = vm.context.styles().ok();
    for (name, item) in items {
        if matches!(item, ast::Pattern::Placeholder(_)) {
            continue;
        }
        let field = match name.as_str() {
            "label" => content.get_by_name("label"),
            _ => content.get(elem.field_id(&name).unwrap(), styles),
        };
        let Ok(v) = field else {
            return Ok(Err(error!(name.span(), "value does not match")));
        };
        if let Err(diag) = collect(vm, item, v, leaves, out)? {
            return Ok(Err(diag));
        }
    }

    Ok(Ok(()))
}

/// Patterns for the fields of a type, each with the index of its field.
type FieldPatterns<'a> = Vec<(usize, ast::Pattern<'a>)>;

/// The patterns a constructor pattern has for the fields of its type, with the
/// index of the field each one is for, and its sink, if any. Positional
/// patterns are for the fields in definition order, named ones for the field
/// with their name. Without a sink, the patterns must cover all fields.
fn constructor_items<'a>(
    ty: &CustomType,
    destruct: ast::Destructuring<'a>,
) -> SourceResult<(FieldPatterns<'a>, Option<ast::Spread<'a>>)> {
    let mut items = FieldPatterns::new();
    let mut sink = None;
    let mut positional = 0;
    for item in destruct.items() {
        let (index, pattern) = match item {
            ast::DestructuringItem::Pattern(pattern) => {
                positional += 1;
                (positional - 1, pattern)
            }
            ast::DestructuringItem::Named(named) => {
                let Some(index) = ty.field_index(&named.name()) else {
                    return Err(bad_constructor_item(ty, destruct, item));
                };
                (index, named.pattern())
            }
            ast::DestructuringItem::Spread(spread) => {
                sink = Some(spread);
                continue;
            }
        };
        if index >= ty.fields().len() || items.iter().any(|&(i, _)| i == index) {
            return Err(bad_constructor_item(ty, destruct, item));
        }
        items.push((index, pattern));
    }

    if sink.is_none() && items.len() < ty.fields().len() {
        return Err(missing_constructor_fields(ty, destruct, &items));
    }

    Ok((items, sink))
}

/// The error for a field of an instance that a constructor pattern cannot
/// read.
#[cold]
fn unknown_field(err: FieldAccessError, content: &Content, name: &str) -> HintedString {
    let mut error = HintedString::from(err.message(content, name));
    if err == FieldAccessError::Unset {
        error.hint("match within `context` to read the field from set rules");
    }
    error
}

/// The error for a constructor pattern whose path is not a type with fields.
#[cold]
fn not_a_constructor(path: ast::Expr, value: &Value) -> EcoVec<SourceDiagnostic> {
    let error = match value {
        Value::Variant(variant) => error!(
            path.span(), "{} has no fields", variant.repr();
            hint: "match it without parentheses: `{}`", variant.repr()
        ),
        Value::Type(ty) if ty.to_enum().is_some() => error!(
            path.span(), "enum {ty} has no fields";
            hint: "destructure one of its variants with fields instead"
        ),
        _ => error!(
            path.span(), "expected a type with fields, found {}", value.ty();
            hint: "only instances of types declared with `type` and of \
                   enum variants with fields can be destructured like this"
        ),
    };
    eco_vec![error]
}

/// The error for a pattern in a constructor pattern that has no field to
/// destructure: one too many, an unknown name, or a field destructured twice.
#[cold]
fn bad_constructor_item(
    ty: &CustomType,
    destruct: ast::Destructuring,
    item: ast::DestructuringItem,
) -> EcoVec<SourceDiagnostic> {
    let fields = ty.fields();
    let positional = destruct
        .items()
        .filter(|item| matches!(item, ast::DestructuringItem::Pattern(_)))
        .count();
    let error = match item {
        ast::DestructuringItem::Named(named)
            if ty.field_index(&named.name()).is_none() =>
        {
            let names: Vec<_> =
                fields.iter().map(|f| eco_format!("`{}`", f.name)).collect();
            error!(
                named.name().span(),
                "{} does not have field `{}`", ty.name(), named.name().get();
                hint: "the fields of {} are {}",
                ty.name(), repr::separated_list(&names, "and")
            )
        }
        ast::DestructuringItem::Pattern(_) if positional > fields.len() => error!(
            destruct.span(), "too many fields to destructure";
            hint: "{} has {} {}, but the pattern destructures {positional}",
            ty.name(),
            fields.len(),
            if fields.len() == 1 { "field" } else { "fields" }
        ),
        _ => error!(item.span(), "this field is already destructured"),
    };
    eco_vec![error]
}

/// The error for a constructor pattern without a sink that leaves fields out.
#[cold]
fn missing_constructor_fields(
    ty: &CustomType,
    destruct: ast::Destructuring,
    items: &[(usize, ast::Pattern)],
) -> EcoVec<SourceDiagnostic> {
    let missing: Vec<_> = ty
        .fields()
        .iter()
        .enumerate()
        .filter(|(index, _)| !items.iter().any(|(i, _)| i == index))
        .map(|(_, f)| eco_format!("`{}`", f.name))
        .collect();
    eco_vec![error!(
        destruct.span(),
        "not enough fields to destructure";
        hint: "the pattern leaves out {} of {}",
        repr::separated_list(&missing, "and"),
        ty.name();
        hint: "add `..` to ignore the remaining fields"
    )]
}

fn collect_array<'a>(
    vm: &mut Vm,
    destruct: ast::Destructuring<'a>,
    value: Array,
    leaves: Leaves,
    out: &mut Bindings<'a>,
) -> SourceResult<Fit> {
    let len = value.as_slice().len();
    let mut i = 0;

    for p in destruct.items() {
        match p {
            ast::DestructuringItem::Pattern(pattern) => {
                let Ok(v) = value.at(i as i64, None) else {
                    return Ok(Err(wrong_number_of_elements(destruct, len)));
                };
                if let Err(diag) = collect(vm, pattern, v, leaves, out)? {
                    return Ok(Err(diag));
                }
                i += 1;
            }
            ast::DestructuringItem::Spread(spread) => {
                let sink_size = (1 + len).checked_sub(destruct.items().count());
                let sink = sink_size.and_then(|s| value.as_slice().get(i..i + s));
                let (Some(sink_size), Some(sink)) = (sink_size, sink) else {
                    return Ok(Err(wrong_number_of_elements(destruct, len)));
                };
                if let Some(expr) = spread.sink_expr() {
                    out.push((expr, Value::Array(sink.into())));
                }
                i += sink_size;
            }
            ast::DestructuringItem::Named(named) => {
                return Ok(Err(error!(
                    named.span(),
                    "cannot destructure named pattern from an array"
                )));
            }
        }
    }

    if i < len {
        return Ok(Err(wrong_number_of_elements(destruct, len)));
    }

    Ok(Ok(()))
}

fn collect_dict<'a>(
    vm: &mut Vm,
    destruct: ast::Destructuring<'a>,
    dict: Dict,
    leaves: Leaves,
    out: &mut Bindings<'a>,
) -> SourceResult<Fit> {
    let mut sink = None;
    let mut used = FxHashSet::default();

    for p in destruct.items() {
        match p {
            // Shorthand for a direct identifier, maybe with a type hint.
            ast::DestructuringItem::Pattern(pattern) => {
                let Some(ident) = shorthand(pattern) else {
                    return Ok(Err(error!(
                        pattern.span(),
                        "cannot destructure unnamed pattern from dictionary"
                    )));
                };
                let v = match dict.get(&ident) {
                    Ok(v) => v.clone(),
                    Err(message) => {
                        return Ok(Err(SourceDiagnostic::error(ident.span(), message)));
                    }
                };
                if let Err(diag) = collect(vm, pattern, v, leaves, out)? {
                    return Ok(Err(diag));
                }
                used.insert(ident.get().clone());
            }
            ast::DestructuringItem::Named(named) => {
                let name = named.name();
                let v = match dict.get(&name) {
                    Ok(v) => v.clone(),
                    Err(message) => {
                        return Ok(Err(SourceDiagnostic::error(name.span(), message)));
                    }
                };
                if let Err(diag) = collect(vm, named.pattern(), v, leaves, out)? {
                    return Ok(Err(diag));
                }
                used.insert(name.get().clone());
            }
            ast::DestructuringItem::Spread(spread) => sink = spread.sink_expr(),
        }
    }

    if let Some(expr) = sink {
        let mut sink = Dict::new();
        for (key, value) in dict {
            if !used.contains(key.as_str()) {
                sink.insert(key, value);
            }
        }
        out.push((expr, Value::Dict(sink)));
    }

    Ok(Ok(()))
}

/// The key that a shorthand item in a dictionary destructuring binds: `a`
/// or `a is int`.
fn shorthand(pattern: ast::Pattern) -> Option<ast::Ident> {
    match pattern {
        ast::Pattern::Normal(ast::Expr::Ident(ident)) => Some(ident),
        ast::Pattern::Typed(typed) => shorthand(typed.pattern()),
        _ => None,
    }
}

/// The error message when the number of elements of the destructuring and the
/// array is mismatched.
#[cold]
fn wrong_number_of_elements(
    destruct: ast::Destructuring,
    len: usize,
) -> SourceDiagnostic {
    let mut count = 0;
    let mut spread = false;

    for p in destruct.items() {
        match p {
            ast::DestructuringItem::Pattern(_) => count += 1,
            ast::DestructuringItem::Spread(_) => spread = true,
            ast::DestructuringItem::Named(_) => {}
        }
    }

    let quantifier = if len > count { "too many" } else { "not enough" };
    let expected = match (spread, count) {
        (true, 1) => "at least 1 element".into(),
        (true, c) => eco_format!("at least {c} elements"),
        (false, 0) => "an empty array".into(),
        (false, 1) => "a single element".into(),
        (false, c) => eco_format!("{c} elements",),
    };

    error!(
        destruct.span(), "{quantifier} elements to destructure";
        hint: "the provided array has a length of {len}, \
               but the pattern expects {expected}";
    )
}
