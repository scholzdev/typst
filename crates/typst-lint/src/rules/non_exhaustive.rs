use std::collections::HashMap;

use ecow::{EcoString, eco_format};
use typst_library::diag::SourceDiagnostic;
use typst_library::foundations::repr;
use typst_syntax::ast::AstNode;
use typst_syntax::{LinkedNode, Span, SyntaxKind, SyntaxNode, ast};

use super::scope::resolve;
use crate::{File, walk};

pub const DOCS: &str = "\
A `match` over the variants of an enum that has no arm for some of them.

When a variant without an arm arrives, the `match` fails with an error. The \
rule checks matches whose arms refer to an enum declared in the same file. \
Only unguarded arms count, and a variant with fields only counts as handled \
if its fields are all bound to names, as in `shape.circle(r)` or \
`shape.circle(..)`. In the enum's default show rule, or a show rule on the \
enum, only variants with fields need an arm. Add an arm for each missing \
variant, or a `_ => ..` arm.";

pub fn check(file: &File, sink: &mut Vec<SourceDiagnostic>) {
    for (node, missing) in findings(file) {
        let list = repr::separated_list(&missing, "and");
        let (arm, arms, these, them) = match missing.len() {
            1 => ("arm", "an arm", "this variant", "it"),
            _ => ("arms", "arms", "one of these variants", "them"),
        };
        let span = node
            .children()
            .find(|child| child.kind() == SyntaxKind::Match)
            .map_or(node.span(), |keyword| keyword.span());
        sink.push(
            SourceDiagnostic::warning(
                span,
                eco_format!("`match` has no {arm} for {list}"),
            )
            .with_hint(eco_format!("the `match` fails when {these} arrives"))
            .with_hint(eco_format!("add {arms} for {them}, or a `_ => ..` arm")),
        );
    }
}

/// The matches of a file that miss variants of an enum, with the missing
/// variants in declaration order.
pub fn findings<'a>(file: &File<'a>) -> Vec<(&'a SyntaxNode, Vec<EcoString>)> {
    let root = file.source.root();
    let mut names = Names::default();
    names.declare(root);
    if !names.decls.values().any(|decl| matches!(decl, Decl::Enum(_))) {
        return vec![];
    }

    names.targets = resolve(root, file.is_main).targets;
    let mut found = vec![];
    walk(&LinkedNode::new(root), &mut |node| {
        if let Some(expr) = node.cast::<ast::MatchExpr>()
            && let Some(missing) = names.missing(expr)
            && !missing.is_empty()
        {
            found.push((node.get(), missing));
        }
    });
    found
}

/// A type or enum that the file declares.
#[derive(Copy, Clone)]
enum Decl<'a> {
    Type,
    Enum(ast::EnumDef<'a>),
}

/// What a path in a pattern refers to.
enum Target<'a> {
    /// An enum declared in the file, with the span of its name.
    Enum(Span, ast::EnumDef<'a>),
    /// The variant of such an enum with this index, and whether it has fields.
    Variant(Span, usize, bool),
    /// A custom type declared in the file, whose instances are never
    /// variants.
    Type,
    /// Anything else, which could hold a variant.
    Unknown,
}

/// What the function of a show rule receives.
#[derive(Copy, Clone)]
enum Shown {
    /// Instances of the variants with fields of the enum with this name, as
    /// the default show rule in the enum's body.
    Body(Span),
    /// The elements that the selector identifier with this span selects.
    Selector(Span),
    /// Other content.
    Other,
}

/// The declarations of a file and what its identifiers refer to.
#[derive(Default)]
struct Names<'a> {
    /// The types and enums that the file declares, by the span of their name.
    decls: HashMap<Span, Decl<'a>>,
    /// The parameters of show rule functions, by their span, and what they
    /// receive.
    shown: HashMap<Span, Shown>,
    /// What each identifier refers to, from its span to the span of the name
    /// it refers to.
    targets: HashMap<Span, Span>,
}

impl<'a> Names<'a> {
    /// Finds the declarations and show rules in a syntax tree. An enum comes
    /// before its body, so its default show rule is recorded before the
    /// traversal reaches that show rule.
    fn declare(&mut self, root: &'a SyntaxNode) {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            match node.cast() {
                Some(ast::Expr::TypeDef(def)) => {
                    self.decls.insert(def.name().span(), Decl::Type);
                }
                Some(ast::Expr::EnumDef(def)) => {
                    self.decls.insert(def.name().span(), Decl::Enum(def));
                    let exprs =
                        def.body().into_iter().flat_map(|body| body.body().exprs());
                    for expr in exprs {
                        if let ast::Expr::ShowRule(rule) = expr
                            && rule.selector().is_none()
                            && let Some(param) = show_param(rule)
                        {
                            self.shown.insert(param, Shown::Body(def.name().span()));
                        }
                    }
                }
                Some(ast::Expr::ShowRule(rule)) if let Some(param) = show_param(rule) => {
                    let shown = match rule.selector() {
                        Some(ast::Expr::Ident(ident)) => Shown::Selector(ident.span()),
                        _ => Shown::Other,
                    };
                    self.shown.entry(param).or_insert(shown);
                }
                _ => {}
            }
            stack.extend(node.children());
        }
    }

    /// The variants of the enum that a match is about that no arm handles,
    /// in declaration order. Returns `None` if the arms do not refer to
    /// exactly one enum of the file, or if it is unclear what they handle.
    fn missing(&self, expr: ast::MatchExpr) -> Option<Vec<EcoString>> {
        // A literal is no variant, so the match yields `none` for it.
        let scrutinee = expr.scrutinee()?;
        if is_literal(scrutinee) {
            return None;
        }

        let mut arms = Arms { names: self, enums: vec![], handled: vec![] };
        for arm in expr.arms() {
            arms.visit(arm.pattern(), arm.guard().is_some()).ok()?;
        }

        let [enum_] = arms.enums[..] else { return None };
        let Decl::Enum(def) = self.decls[&enum_] else { return None };

        // A show rule on the enum only receives instances of its variants
        // with fields. Other show rules receive a part of those, or content
        // that is no variant at all.
        let only_fields = match self.shown(scrutinee) {
            None => false,
            Some(Shown::Body(shown)) if shown == enum_ => true,
            Some(Shown::Selector(ident)) if self.targets.get(&ident) == Some(&enum_) => {
                true
            }
            Some(_) => return None,
        };

        let name = def.name();
        Some(
            def.variants()
                .children()
                .enumerate()
                .filter(|(index, _)| !arms.handled.contains(&(enum_, *index)))
                .filter(|(_, variant)| !only_fields || variant.params().is_some())
                .map(|(_, variant)| match variant.params() {
                    Some(_) => {
                        eco_format!("`{}.{}(..)`", name.get(), variant.name().get())
                    }
                    None => eco_format!("`{}.{}`", name.get(), variant.name().get()),
                })
                .collect(),
        )
    }

    /// What a show rule passes to the scrutinee, if it is the parameter of
    /// a show rule's function.
    fn shown(&self, scrutinee: ast::Expr) -> Option<Shown> {
        let ast::Expr::Ident(ident) = scrutinee else { return None };
        self.shown.get(self.targets.get(&ident.span())?).copied()
    }

    /// What a path like `art.info` or `art` refers to.
    fn target(&self, expr: ast::Expr) -> Target<'a> {
        match expr {
            ast::Expr::Ident(ident) => match self.decl(ident) {
                Some((span, Decl::Enum(def))) => Target::Enum(span, def),
                Some((_, Decl::Type)) => Target::Type,
                None => Target::Unknown,
            },
            ast::Expr::FieldAccess(access)
                if let ast::Expr::Ident(ident) = access.target()
                    && let Some((span, Decl::Enum(def))) = self.decl(ident) =>
            {
                def.variants()
                    .children()
                    .enumerate()
                    .find(|(_, variant)| variant.name().get() == access.field().get())
                    .map_or(Target::Unknown, |(index, variant)| {
                        Target::Variant(span, index, variant.params().is_some())
                    })
            }
            _ => Target::Unknown,
        }
    }

    /// The declaration that an identifier refers to.
    fn decl(&self, ident: ast::Ident) -> Option<(Span, Decl<'a>)> {
        let span = *self.targets.get(&ident.span())?;
        Some((span, *self.decls.get(&span)?))
    }
}

/// The span of the parameter of a show rule's function, if it has exactly
/// one parameter that is a plain name.
fn show_param(rule: ast::ShowRule) -> Option<Span> {
    let ast::Expr::Closure(closure) = rule.transform() else { return None };
    let mut params = closure.params().children();
    match (params.next(), params.next()) {
        (Some(ast::Param::Pos(ast::Pattern::Normal(ast::Expr::Ident(param)))), None) => {
            Some(param.span())
        }
        _ => None,
    }
}

/// What the arms of a match handle.
struct Arms<'a> {
    names: &'a Names<'a>,
    /// The enums that the arms refer to.
    enums: Vec<Span>,
    /// The variants that unguarded arms handle completely, as the enum and
    /// the variant's index.
    handled: Vec<(Span, usize)>,
}

/// The match handles every value, or it is unclear which variants it handles.
struct Skip;

impl Arms<'_> {
    /// Records what a pattern refers to and, unless the arm has a guard,
    /// which variants it handles. This mirrors how the compiler finds the
    /// variants without an arm.
    fn visit(&mut self, pattern: ast::Pattern, guarded: bool) -> Result<(), Skip> {
        match pattern {
            ast::Pattern::Normal(path @ ast::Expr::FieldAccess(_)) => {
                self.path(path, guarded, false)?;
            }
            // Literals, ranges and destructuring patterns never match a variant.
            ast::Pattern::Normal(expr) if is_literal(expr) => {}
            ast::Pattern::Destructuring(_) | ast::Pattern::Range(_) => {}
            // A name or `_` matches every value, and any other expression,
            // like a function call, could yield a variant.
            ast::Pattern::Normal(_) | ast::Pattern::Placeholder(_) => {
                if !guarded {
                    return Err(Skip);
                }
            }
            ast::Pattern::Parenthesized(parenthesized) => {
                self.visit(parenthesized.pattern(), guarded)?;
            }
            ast::Pattern::Or(or) => {
                for alternative in or.alternatives() {
                    self.visit(alternative, guarded)?;
                }
            }
            ast::Pattern::Constructor(constructor) => {
                let binds = constructor.fields().items().all(|item| match item {
                    ast::DestructuringItem::Pattern(pattern) => irrefutable(pattern),
                    ast::DestructuringItem::Named(named) => irrefutable(named.pattern()),
                    ast::DestructuringItem::Spread(_) => true,
                });
                self.path(constructor.path(), guarded || !binds, true)?;
            }
            ast::Pattern::Typed(typed) => {
                self.hint(typed.hint(), guarded || !irrefutable(typed.pattern()))?;
            }
        }
        Ok(())
    }

    /// Records the variant that a path in a pattern compares with, or whose
    /// fields it destructures.
    fn path(
        &mut self,
        path: ast::Expr,
        guarded: bool,
        destructures: bool,
    ) -> Result<(), Skip> {
        match self.names.target(path) {
            Target::Variant(enum_, index, fields) => {
                self.refer(enum_);
                if !guarded && fields == destructures {
                    self.handled.push((enum_, index));
                }
            }
            Target::Enum(enum_, _) => self.refer(enum_),
            Target::Type => {}
            Target::Unknown if guarded => {}
            Target::Unknown => return Err(Skip),
        }
        Ok(())
    }

    /// Records the variants that the type pattern of `x is ..` accepts.
    fn hint(&mut self, hint: ast::Expr, guarded: bool) -> Result<(), Skip> {
        match hint {
            ast::Expr::Parenthesized(parenthesized) => {
                self.hint(parenthesized.expr(), guarded)?;
            }
            ast::Expr::Binary(binary) if binary.op() == ast::BinOp::Union => {
                self.hint(binary.lhs(), guarded)?;
                self.hint(binary.rhs(), guarded)?;
            }
            ast::Expr::OptionalType(optional) => self.hint(optional.ty(), guarded)?,
            ast::Expr::None(_) => {}
            _ => match self.names.target(hint) {
                Target::Enum(enum_, def) => {
                    self.refer(enum_);
                    if !guarded {
                        let count = def.variants().children().count();
                        self.handled.extend((0..count).map(|index| (enum_, index)));
                    }
                }
                Target::Variant(enum_, index, _) => {
                    self.refer(enum_);
                    if !guarded {
                        self.handled.push((enum_, index));
                    }
                }
                Target::Type => {}
                Target::Unknown if guarded => {}
                Target::Unknown => return Err(Skip),
            },
        }
        Ok(())
    }

    fn refer(&mut self, enum_: Span) {
        if !self.enums.contains(&enum_) {
            self.enums.push(enum_);
        }
    }
}

/// Whether an expression is a literal, whose value is never a variant.
fn is_literal(expr: ast::Expr) -> bool {
    matches!(
        expr,
        ast::Expr::None(_)
            | ast::Expr::Auto(_)
            | ast::Expr::Bool(_)
            | ast::Expr::Int(_)
            | ast::Expr::Float(_)
            | ast::Expr::Numeric(_)
            | ast::Expr::Str(_)
            | ast::Expr::InterpolatedStr(_)
            | ast::Expr::Array(_)
            | ast::Expr::Dict(_)
            | ast::Expr::ContentBlock(_)
    )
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
