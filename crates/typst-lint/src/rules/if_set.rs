use ecow::eco_format;
use typst_library::diag::SourceDiagnostic;
use typst_syntax::ast::AstNode;
use typst_syntax::{LinkedNode, ast};

use super::block_exprs;
use crate::{File, walk};

pub const DOCS: &str = "\
A set, show, revoke, or unset rule at the end of a conditional's block, which has \
no effect.

Set, show, revoke, and unset rules only style the content that follows them in the \
same block. Write `set text(red) if draft` to apply a set rule conditionally to \
the rest of the document.";

pub fn check(file: &File, sink: &mut Vec<SourceDiagnostic>) {
    walk(&LinkedNode::new(file.source.root()), &mut |node| {
        let Some(conditional) = node.cast::<ast::Conditional>() else { return };
        let else_body = conditional.else_body();
        // A condition that binds names can't move into a `set .. if`.
        let condition = Some(conditional.condition()).filter(|&condition| {
            else_body.is_none()
                && conditional.unwrap().is_none()
                && ast::condition_patterns(condition).is_empty()
        });
        inspect(conditional.if_body(), condition, sink);
        if let Some(body) = else_body {
            inspect(body, None, sink);
        }
    });
}

/// Reports the rules at the end of a conditional's body. The condition is
/// given if the rule could move into a `set .. if` instead.
fn inspect(
    body: ast::Expr,
    condition: Option<ast::Expr>,
    sink: &mut Vec<SourceDiagnostic>,
) {
    let Some(exprs) = block_exprs(body) else { return };
    let styled = exprs.iter().rposition(|expr| !is_inert(expr)).map_or(0, |i| i + 1);
    for expr in &exprs[styled..] {
        let keyword = match expr {
            ast::Expr::SetRule(_) => "set",
            ast::Expr::ShowRule(_) => "show",
            ast::Expr::RevokeRule(_) => "revoke",
            ast::Expr::UnsetRule(_) => "unset",
            _ => continue,
        };
        let message =
            eco_format!("`{keyword}` inside `if` has no effect outside the block");
        let rule = match exprs.as_slice() {
            [ast::Expr::SetRule(set)] if set.condition().is_none() => {
                Some(set.to_untyped())
            }
            [ast::Expr::RevokeRule(revoke)] if revoke.condition().is_none() => {
                Some(revoke.to_untyped())
            }
            [ast::Expr::UnsetRule(unset)] if unset.condition().is_none() => {
                Some(unset.to_untyped())
            }
            _ => None,
        };
        let hint = match (condition, rule) {
            (Some(condition), Some(rule)) => eco_format!(
                "use `{} if {}`",
                rule.full_text(),
                condition.to_untyped().full_text()
            ),
            _ => "set and show rules only apply to the rest of the block they are in"
                .into(),
        };
        sink.push(SourceDiagnostic::warning(expr.span(), message).with_hint(hint));
    }
}

/// Whether an expression produces no content, so that rules before it have
/// nothing to style.
fn is_inert(expr: &ast::Expr) -> bool {
    matches!(
        expr,
        ast::Expr::SetRule(_)
            | ast::Expr::ShowRule(_)
            | ast::Expr::RevokeRule(_)
            | ast::Expr::UnsetRule(_)
            | ast::Expr::LetBinding(_)
            | ast::Expr::TypeDef(_)
            | ast::Expr::EnumDef(_)
            | ast::Expr::ModuleImport(_)
    )
}
