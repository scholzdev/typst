use typst_library::diag::SourceDiagnostic;
use typst_syntax::ast::AstNode;
use typst_syntax::{LinkedNode, Span, SyntaxKind, ast};

use super::non_exhaustive::findings;
use crate::{File, walk};

pub const DOCS: &str = "\
A `match` without an arm that matches every value.

When no arm matches, a `match` silently returns `none`. An explicit \
`_ => ..` arm documents what should happen with other values. A match over \
enum variants is left to `non-exhaustive-match`.";

pub fn check(file: &File, sink: &mut Vec<SourceDiagnostic>) {
    // The matches that `non-exhaustive-match` reports. Its hint already
    // suggests a `_ => ..` arm, so they get no second warning.
    let mut non_exhaustive: Option<Vec<Span>> = None;
    walk(&LinkedNode::new(file.source.root()), &mut |node| {
        let Some(expr) = node.cast::<ast::MatchExpr>() else { return };
        // The arms of a match without a subject are conditions, not patterns.
        if expr.scrutinee().is_none() {
            return;
        }
        let arms: Vec<ast::MatchArm> =
            expr.arms().filter(|arm| arm.guard().is_none()).collect();
        if arms.iter().any(|arm| catches_all(arm.pattern()))
            || covers_bools(&arms)
            || compares_paths(&arms)
            || non_exhaustive
                .get_or_insert_with(|| {
                    findings(file).into_iter().map(|(node, _)| node.span()).collect()
                })
                .contains(&node.span())
        {
            return;
        }
        let span = node
            .children()
            .find(|child| child.kind() == SyntaxKind::Match)
            .map_or(expr.span(), |keyword| keyword.span());
        sink.push(
            SourceDiagnostic::warning(span, "`match` has no `_` arm")
                .with_hint("if no arm matches, the result is `none`")
                .with_hint("add a `_ => ..` arm to handle all other values"),
        );
    });
}

/// Whether a pattern matches every value.
fn catches_all(pattern: ast::Pattern) -> bool {
    match pattern {
        ast::Pattern::Placeholder(_) | ast::Pattern::Normal(ast::Expr::Ident(_)) => true,
        ast::Pattern::Parenthesized(parenthesized) => {
            catches_all(parenthesized.pattern())
        }
        ast::Pattern::Or(or) => or.alternatives().any(catches_all),
        _ => false,
    }
}

/// Whether all unguarded arms compare with paths like `art.info` or
/// destructure them like `shape.circle(r)`. Such a match usually handles the
/// variants of an enum, and a variant that no arm handles is an error instead
/// of `none`.
fn compares_paths(arms: &[ast::MatchArm]) -> bool {
    !arms.is_empty() && arms.iter().all(|arm| is_path(arm.pattern()))
}

fn is_path(pattern: ast::Pattern) -> bool {
    match pattern {
        ast::Pattern::Normal(ast::Expr::FieldAccess(_)) => true,
        ast::Pattern::Constructor(constructor) => {
            matches!(constructor.path(), ast::Expr::FieldAccess(_))
        }
        ast::Pattern::Parenthesized(parenthesized) => is_path(parenthesized.pattern()),
        ast::Pattern::Or(or) => or.alternatives().all(is_path),
        _ => false,
    }
}

/// Whether unguarded arms match both `true` and `false`.
fn covers_bools(arms: &[ast::MatchArm]) -> bool {
    let mut seen = [false; 2];
    for arm in arms {
        mark_bools(arm.pattern(), &mut seen);
    }
    seen == [true; 2]
}

fn mark_bools(pattern: ast::Pattern, seen: &mut [bool; 2]) {
    match pattern {
        ast::Pattern::Normal(ast::Expr::Bool(value)) => seen[value.get() as usize] = true,
        ast::Pattern::Parenthesized(parenthesized) => {
            mark_bools(parenthesized.pattern(), seen);
        }
        ast::Pattern::Or(or) => or.alternatives().for_each(|alt| mark_bools(alt, seen)),
        _ => {}
    }
}
