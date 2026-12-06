use ecow::{EcoVec, eco_format, eco_vec};
use typst_library::diag::{
    At, HintedStrResult, HintedString, SourceDiagnostic, SourceResult, StrResult, bail,
    error, warning,
};
use typst_library::foundations::{
    CustomType, Element, EnumType, Func, Recipe, Revoke, RevokeTarget, RuleId, Selector,
    ShowableSelector, Style, StyleChain, Styles, Transformation, Value,
};
use typst_library::layout::{BlockElem, PageElem};
use typst_library::model::ParElem;
use typst_syntax::ast::{self, AstNode};
use typst_utils::SmallBitSet;

use crate::{Eval, Vm, hint_if_shadowed_std};

impl Eval for ast::SetRule<'_> {
    type Output = Styles;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        if let Some(condition) = self.condition()
            && !condition.eval(vm)?.cast::<bool>().at(condition.span())?
        {
            return Ok(Styles::new());
        }

        let target_expr = self.target();
        let target = target_expr.eval(vm)?;
        reject_enum(&target, "set").at(target_expr.span())?;
        let target = target
            .cast::<Func>()
            .map_err(|err| hint_if_shadowed_std(vm, &target_expr, err))
            .at(target_expr.span())?;
        if target.to_element().is_none() && target.to_custom().is_none() {
            bail!(target_expr.span(), "only element functions can be used in set rules");
        }

        let args = self.args().eval(vm)?.spanned(self.span());
        let styles = match target.to_element() {
            Some(element) => element.set(&mut vm.engine, args)?,
            None => target.to_custom().unwrap().set(args, vm.context.styles().ok())?,
        };
        Ok(styles.spanned(self.span()).liftable())
    }
}

/// Fails for an enum as the target of a set or unset rule. Its variants have
/// different fields, so only a variant can be the target.
fn reject_enum(target: &Value, rule: &str) -> HintedStrResult<()> {
    if let Value::Type(ty) = target
        && let Some(enum_) = ty.to_enum()
    {
        return Err(enum_rule_error(enum_, rule));
    }
    Ok(())
}

#[cold]
fn enum_rule_error(enum_: &EnumType, rule: &str) -> HintedString {
    let mut error =
        HintedString::from(eco_format!("enums cannot be used in {rule} rules"));
    match enum_.variant_types().next() {
        Some(custom) => error.hint(eco_format!(
            "{rule} the fields of a variant instead, like `{rule} {}(..)`",
            custom.name()
        )),
        None => {
            error.hint(eco_format!("enum {} has no variants with fields", enum_.name()));
        }
    }
    error
}

impl Eval for ast::ShowRule<'_> {
    type Output = Recipe;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        let selector = self
            .selector()
            .map(|sel| {
                sel.eval(vm)?
                    .cast::<ShowableSelector>()
                    .map_err(|err| hint_if_shadowed_std(vm, &sel, err))
                    .at(sel.span())
            })
            .transpose()?
            .map(|selector| selector.0);

        let transform = self.transform();
        let transform = match transform {
            ast::Expr::SetRule(set) => Transformation::Style(set.eval(vm)?),
            ast::Expr::RevokeRule(revoke) => Transformation::Style(revoke.eval(vm)?),
            ast::Expr::UnsetRule(unset) => Transformation::Style(unset.eval(vm)?),
            expr => expr.eval(vm)?.cast::<Transformation>().at(transform.span())?,
        };

        let recipe = Recipe::new(selector, transform, self.span());
        check_show_page_rule(vm, &recipe);
        check_show_par_set_block(vm, &recipe);

        Ok(recipe)
    }
}

/// Evaluates a set rule that is not a statement of a block to a value that
/// holds the rule. Apply it with `show: rule`, remove it with `revoke rule`.
#[inline(never)]
pub(crate) fn set_value(vm: &mut Vm, set: ast::SetRule) -> SourceResult<Value> {
    let styles = set.eval(vm)?;
    Ok(Value::Styles(styles.with_rule(RuleId::new())))
}

/// Evaluates a show rule that is not a statement of a block to a value that
/// holds the rule. Apply it with `show: rule`, remove it with `revoke rule`.
#[inline(never)]
pub(crate) fn show_value(vm: &mut Vm, show: ast::ShowRule) -> SourceResult<Value> {
    let recipe = show.eval(vm)?;
    if recipe.selector().is_none() {
        bail!(
            show.span(),
            "a show rule without a selector cannot be used as a value";
            hint: "write `show: ..` directly in the scope it should apply to";
        );
    }
    let styles = Styles::from(Style::from(recipe));
    Ok(Value::Styles(styles.with_rule(RuleId::new())))
}

impl Eval for ast::RevokeRule<'_> {
    type Output = Styles;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        if let Some(condition) = self.condition()
            && !condition.eval(vm)?.cast::<bool>().at(condition.span())?
        {
            return Ok(Styles::new());
        }

        let expr = self.selector();
        let value = expr.eval(vm)?;
        if let Value::Styles(styles) = &value {
            if self.builtin() {
                bail!(
                    expr.span(),
                    "`with builtin` requires an element function or `where` selector"
                );
            }
            // A rule that was never active or whose condition failed has no
            // identity, so there is nothing to revoke.
            return Ok(styles.rule().map_or_else(Styles::new, |id| {
                Style::from(Revoke::new(RevokeTarget::Rule(id), self.span())).into()
            }));
        }
        let selector = value
            .cast::<ShowableSelector>()
            .map_err(|err| hint_if_shadowed_std(vm, &expr, err))
            .at(expr.span())?;

        if self.builtin() {
            check_builtin_selector(&selector.0).at(expr.span())?;
        }
        let mut revoke = Revoke::new(RevokeTarget::Show(selector.0), self.span());
        if self.builtin() {
            revoke = revoke.with_builtin();
        }
        Ok(Style::from(revoke).into())
    }
}

impl Eval for ast::UnsetRule<'_> {
    type Output = Styles;

    fn eval(self, vm: &mut Vm) -> SourceResult<Self::Output> {
        if let Some(condition) = self.condition()
            && !condition.eval(vm)?.cast::<bool>().at(condition.span())?
        {
            return Ok(Styles::new());
        }

        let target_expr = self.target();
        let target = target_expr
            .eval(vm)
            .map_err(|err| unset_where_error(&target_expr).unwrap_or(err))?;
        reject_enum(&target, "unset").at(target_expr.span())?;
        let target = target
            .cast::<Func>()
            .map_err(|err| hint_if_shadowed_std(vm, &target_expr, err))
            .at(target_expr.span())?;
        let fields = self.fields();
        let target = if let Some(elem) = target.to_element() {
            let fields = fields
                .map(|args| {
                    unset_fields(args, elem.name(), |name| unset_field(elem, name))
                })
                .transpose()?;
            RevokeTarget::Unset { elem, fields }
        } else if let Some(ty) = target.to_custom() {
            let fields = fields
                .map(|args| {
                    unset_fields(args, ty.name(), |name| unset_custom_field(ty, name))
                })
                .transpose()?;
            RevokeTarget::UnsetCustom { ty: ty.clone(), fields }
        } else {
            bail!(
                target_expr.span(),
                "only element functions can be used in unset rules"
            );
        };

        Ok(Style::from(Revoke::new(target, self.span())).into())
    }
}

/// An error for an attempt to unset the fields of only some elements, like
/// `unset heading.where(level: 1)`.
fn unset_where_error(expr: &ast::Expr) -> Option<EcoVec<SourceDiagnostic>> {
    let ast::Expr::FieldAccess(access) = expr else { return None };
    if access.field().as_str() != "where" {
        return None;
    }

    let elem = access.target().to_untyped().full_text();
    Some(eco_vec![error!(
        expr.span(),
        "cannot unset fields for only some elements";
        hint: "unset rules apply to all `{elem}` elements";
        hint: "use a show-set rule instead: `show {elem}.where(..): unset {elem}`";
    )])
}

/// Resolves the fields an unset rule on the element or custom type with the
/// given name names: `(fill, size)`.
fn unset_fields(
    args: ast::Args,
    name: &str,
    field: impl Fn(&str) -> HintedStrResult<usize>,
) -> SourceResult<SmallBitSet> {
    let mut fields = SmallBitSet::new();
    let mut any = false;
    for arg in args.items() {
        match arg {
            ast::Arg::Pos(ast::Expr::Ident(ident)) => {
                fields.insert(field(&ident).at(ident.span())?);
                any = true;
            }
            ast::Arg::Named(named) => bail!(
                named.span(),
                "expected field name, found named argument";
                hint: "to change the value of `{}`, use a set rule", named.name().get();
            ),
            _ => bail!(arg.span(), "expected field name"),
        }
    }

    if !any {
        bail!(
            args.span(),
            "expected at least one field";
            hint: "use `unset {name}` to unset all fields";
        );
    }

    Ok(fields)
}

/// Determines the ID of a field of an element that an unset rule names.
fn unset_field(elem: Element, name: &str) -> HintedStrResult<usize> {
    let param = elem.params().iter().find(|param| param.name == name);
    match (elem.field_id(name), param) {
        (Some(id), Some(param)) if param.settable => Ok(id.into()),
        (None, Some(param)) if !param.required => bail!(
            "cannot unset `{name}` of `{}`", elem.name();
            hint: "`{name}` is a shorthand for other fields, unset those instead";
        ),
        (None, None) => {
            bail!("element `{}` does not have field `{name}`", elem.name())
        }
        _ => bail!(
            "cannot unset `{name}` of `{}`", elem.name();
            hint: "only fields that set rules can change can be unset";
        ),
    }
}

/// Determines the index of a field of a custom type that an unset rule names.
fn unset_custom_field(ty: &CustomType, name: &str) -> HintedStrResult<usize> {
    match ty.field_index(name) {
        Some(index) if ty.fields()[index].default.is_some() => Ok(index),
        Some(_) => bail!(
            "cannot unset `{name}` of `{}`", ty.name();
            hint: "only fields that set rules can change can be unset";
        ),
        None => bail!("type `{}` does not have field `{name}`", ty.name()),
    }
}

/// Warns that `show page` rules currently have no effect.
fn check_show_page_rule(vm: &mut Vm, recipe: &Recipe) {
    if let Some(Selector::Elem(elem, _)) = recipe.selector()
        && *elem == Element::of::<PageElem>()
    {
        vm.engine.sink.warn(warning!(
            recipe.span(),
            "`show page` is not supported and has no effect";
            hint: "customize pages with `set page(..)` instead";
        ));
    }
}

/// Migration hint for `show par: set block(spacing: ..)`.
fn check_show_par_set_block(vm: &mut Vm, recipe: &Recipe) {
    if let Some(Selector::Elem(elem, _)) = recipe.selector()
        && *elem == Element::of::<ParElem>()
        && let Transformation::Style(styles) = recipe.transform()
        && let styles = StyleChain::new(styles)
        && (styles.has(BlockElem::above) || styles.has(BlockElem::below))
    {
        vm.engine.sink.warn(warning!(
            recipe.span(),
            "`show par: set block(spacing: ..)` has no effect anymore";
            hint: "write `set par(spacing: ..)` instead";
            hint: "this is specific to paragraphs as they are not considered blocks \
                   anymore";
        ));
    }
}

/// Built-in show-set rules belong to elements, so `revoke .. with builtin`
/// only accepts element selectors.
#[inline(never)]
fn check_builtin_selector(selector: &Selector) -> StrResult<()> {
    if matches!(selector, Selector::Elem(..)) {
        Ok(())
    } else {
        bail!("`with builtin` requires an element function or `where` selector")
    }
}
