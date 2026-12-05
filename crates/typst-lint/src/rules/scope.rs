//! Resolves the names in one file to the definitions in that file.

use ecow::EcoString;
use typst_syntax::ast::AstNode;
use typst_syntax::{Span, SyntaxKind, SyntaxNode, ast};

/// What kind of definition introduced a name.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Kind {
    /// A `let` binding.
    Let,
    /// An imported module or item.
    Import,
    /// A parameter, loop variable, match binding, caught error, or a closure's
    /// own name.
    Other,
}

/// A name defined in the file.
#[derive(Debug, Clone)]
pub struct Definition {
    pub name: EcoString,
    pub span: Span,
    pub kind: Kind,
    /// Whether the definition is a `private let` binding, which other files
    /// cannot import.
    private: bool,
    used: bool,
}

/// What resolving a file's names found.
#[derive(Debug, Default)]
pub struct Resolution {
    /// Definitions that nothing refers to. Top-level definitions are only
    /// included for the entry point or if they are private, as other files
    /// may import them otherwise.
    pub unused: Vec<Definition>,
    /// Identifiers in math that no definition in the file provides.
    pub free_math: Vec<(EcoString, Span)>,
}

/// Resolves the names in a file.
pub fn resolve(root: &SyntaxNode, is_main: bool) -> Resolution {
    let mut resolver = Resolver {
        scopes: vec![vec![]],
        resolution: Resolution::default(),
        groups: 0,
        misses: vec![],
    };
    resolver.visit(root);
    let top = resolver.scopes.pop().unwrap_or_default();
    resolver
        .resolution
        .unused
        .extend(top.into_iter().filter(|def| !def.used && (is_main || def.private)));
    resolver.resolution
}

/// Walks a syntax tree like the compiler evaluates it, tracking scopes.
///
/// This mirrors the compiler's capture analysis for closures.
struct Resolver {
    scopes: Vec<Vec<Definition>>,
    resolution: Resolution,
    /// How many groups of function definitions are being visited.
    groups: usize,
    /// Names that referred to nothing while a group was visited.
    misses: Vec<EcoString>,
}

impl Resolver {
    fn visit(&mut self, node: &SyntaxNode) {
        if matches!(node.kind(), SyntaxKind::Code | SyntaxKind::Markup) {
            self.visit_block(node);
            return;
        }

        match node.cast() {
            Some(ast::Expr::Ident(ident)) => {
                self.refer(ident.get());
            }
            Some(ast::Expr::MathIdent(ident)) => {
                if !self.refer(ident.get()) {
                    self.resolution.free_math.push((ident.get().clone(), ident.span()));
                }
            }

            Some(ast::Expr::CodeBlock(_) | ast::Expr::ContentBlock(_)) => {
                self.enter();
                for child in node.children() {
                    self.visit(child);
                }
                self.exit();
            }

            Some(ast::Expr::FieldAccess(access)) => {
                self.visit(access.target().to_untyped());
            }
            Some(ast::Expr::MathFieldAccess(access)) => {
                self.visit(access.target().to_untyped());
            }

            Some(ast::Expr::Closure(closure)) => {
                for param in closure.params().children() {
                    if let Some(hint) = param.hint() {
                        self.visit(hint.to_untyped());
                    }
                    if let ast::Param::Named(named) = param {
                        self.visit(named.expr().to_untyped());
                    }
                }
                if let Some(ty) = closure.return_type() {
                    self.visit(ty.expr().to_untyped());
                }

                self.enter();
                if let Some(name) = closure.name() {
                    self.define(name, Kind::Other);
                }
                for param in closure.params().children() {
                    match param {
                        ast::Param::Pos(pattern) => self.define_all(pattern, Kind::Other),
                        ast::Param::Named(named) => {
                            self.define(named.name(), Kind::Other);
                        }
                        ast::Param::Spread(spread) => {
                            if let Some(ident) = spread.sink_ident() {
                                self.define(ident, Kind::Other);
                            }
                        }
                    }
                }
                self.visit(closure.body().to_untyped());
                self.exit();
            }

            Some(ast::Expr::LetBinding(binding)) => {
                match binding.kind() {
                    ast::LetBindingKind::Type(def) => self.visit_type_def(def),
                    ast::LetBindingKind::Enum(def) => {
                        for params in def.variants().children().filter_map(|v| v.params())
                        {
                            self.visit_params(params);
                        }
                        self.visit_body(def.name(), def.body());
                    }
                    _ => {}
                }
                if let Some(init) = binding.init() {
                    self.visit(init.to_untyped());
                }
                if let ast::LetBindingKind::Normal(pattern) = binding.kind() {
                    self.visit_pattern_exprs(pattern);
                }
                for ident in binding.kind().bindings() {
                    self.define(ident, Kind::Let);
                    if binding.private()
                        && let Some(def) =
                            self.scopes.last_mut().and_then(|s| s.last_mut())
                    {
                        def.private = true;
                    }
                }
            }

            Some(ast::Expr::ForLoop(each)) => {
                self.visit(each.iterable().to_untyped());
                self.enter();
                self.define_all(each.pattern(), Kind::Other);
                self.visit(each.body().to_untyped());
                self.exit();
            }

            Some(ast::Expr::Conditional(expr)) => {
                self.visit_condition(expr.condition(), expr.if_body());
                if let Some(else_body) = expr.else_body() {
                    self.visit(else_body.to_untyped());
                }
            }

            Some(ast::Expr::WhileLoop(expr)) => {
                self.visit_condition(expr.condition(), expr.body());
            }

            Some(ast::Expr::Binary(expr)) if let Some(pattern) = expr.pattern() => {
                self.visit(expr.lhs().to_untyped());
                self.visit_pattern_exprs(pattern);
            }

            Some(ast::Expr::Match(expr)) => {
                self.visit(expr.scrutinee().to_untyped());
                for arm in expr.arms() {
                    self.visit_pattern_exprs(arm.pattern());
                    self.enter();
                    self.define_all(arm.pattern(), Kind::Other);
                    if let Some(guard) = arm.guard() {
                        self.visit(guard.to_untyped());
                    }
                    self.visit(arm.body().to_untyped());
                    self.exit();
                }
            }

            Some(ast::Expr::Try(expr)) => {
                self.visit(expr.body().to_untyped());
                self.enter();
                if let Some(name) = expr.binding() {
                    self.define(name, Kind::Other);
                }
                self.visit(expr.catch_body().to_untyped());
                self.exit();
            }

            Some(ast::Expr::ModuleImport(import)) => {
                let source = import.source();
                self.visit(source.to_untyped());
                if let Some(name) = import.new_name() {
                    self.define(name, Kind::Import);
                }
                match import.imports() {
                    Some(ast::Imports::Items(items)) => {
                        for item in items.iter() {
                            self.define(item.bound_name(), Kind::Import);
                        }
                    }
                    Some(ast::Imports::Wildcard) => {}
                    None => {
                        // A bare identifier import has no effect, which the
                        // compiler already reports.
                        if import.new_name().is_none()
                            && !matches!(source, ast::Expr::Ident(_))
                            && let Ok(name) = import.bare_name()
                        {
                            self.push(name, source.span(), Kind::Import);
                        }
                    }
                }
            }

            _ => {
                // The name part of a named pair is not a reference.
                if let Some(named) = node.cast::<ast::Named>() {
                    self.visit(named.expr().to_untyped());
                    return;
                }
                for child in node.children() {
                    self.visit(child);
                }
            }
        }
    }

    /// Visits the statements of a block, where function definitions that
    /// directly follow each other can refer to each other.
    fn visit_block(&mut self, node: &SyntaxNode) {
        let mut group = vec![];
        let mut remaining = 0;
        let mut mark = 0;
        for (i, child) in node.children().enumerate() {
            let is_definition = child.cast::<ast::LetBinding>().is_some_and(|binding| {
                matches!(binding.kind(), ast::LetBindingKind::Closure(_))
            });
            if is_definition && remaining == 0 {
                group = ast::function_group(
                    node.children().skip(i).filter_map(SyntaxNode::cast),
                );
                if group.len() > 1 {
                    remaining = group.len();
                    mark = self.misses.len();
                    self.groups += 1;
                }
            }

            self.visit(child);

            if is_definition && remaining > 0 {
                remaining -= 1;
                if remaining == 0 {
                    self.groups -= 1;
                    for name in self.misses.split_off(mark) {
                        if group.iter().any(|member| *member.get() == name) {
                            self.refer(&name);
                        } else if self.groups > 0 {
                            self.misses.push(name);
                        }
                    }
                }
            }
        }
    }

    /// Visits the condition of an `if` or `while` and the body that sees the
    /// condition's bindings.
    fn visit_condition(&mut self, condition: ast::Expr, body: ast::Expr) {
        self.enter();
        self.visit_bound(condition);
        self.visit(body.to_untyped());
        self.exit();
    }

    /// Visits a condition, defining the names of its patterns after `is` for
    /// the operands of `and` that follow them.
    fn visit_bound(&mut self, condition: ast::Expr) {
        if let ast::Expr::Binary(binary) = condition {
            match binary.op() {
                ast::BinOp::And => {
                    self.visit_bound(binary.lhs());
                    self.visit_bound(binary.rhs());
                    return;
                }
                ast::BinOp::Is if let Some(pattern) = binary.pattern() => {
                    self.visit(binary.lhs().to_untyped());
                    self.visit_pattern_exprs(pattern);
                    self.define_all(pattern, Kind::Other);
                    return;
                }
                _ => {}
            }
        }
        self.visit(condition.to_untyped());
    }

    /// Visits the type hints and constant paths in a pattern, which are
    /// evaluated before its bindings are defined.
    fn visit_pattern_exprs(&mut self, pattern: ast::Pattern) {
        match pattern {
            ast::Pattern::Typed(typed) => {
                self.visit(typed.hint().to_untyped());
                self.visit_pattern_exprs(typed.pattern());
            }
            ast::Pattern::Parenthesized(parenthesized) => {
                self.visit_pattern_exprs(parenthesized.pattern());
            }
            ast::Pattern::Destructuring(destructuring) => {
                for item in destructuring.items() {
                    match item {
                        ast::DestructuringItem::Pattern(pattern) => {
                            self.visit_pattern_exprs(pattern);
                        }
                        ast::DestructuringItem::Named(named) => {
                            self.visit_pattern_exprs(named.pattern());
                        }
                        ast::DestructuringItem::Spread(_) => {}
                    }
                }
            }
            ast::Pattern::Or(or) => {
                for alternative in or.alternatives() {
                    self.visit_pattern_exprs(alternative);
                }
            }
            ast::Pattern::Constructor(constructor) => {
                self.visit(constructor.path().to_untyped());
                self.visit_pattern_exprs(ast::Pattern::Destructuring(
                    constructor.fields(),
                ));
            }
            ast::Pattern::Normal(ast::Expr::FieldAccess(access)) => {
                self.visit(access.to_untyped());
            }
            ast::Pattern::Normal(_) | ast::Pattern::Placeholder(_) => {}
        }
    }

    /// Visits a type definition. Its field hints and defaults are evaluated
    /// before its body.
    fn visit_type_def(&mut self, def: ast::TypeDef) {
        self.visit_params(def.params());
        self.visit_body(def.name(), def.body());
    }

    /// Visits the field hints and defaults of a type or an enum variant.
    fn visit_params(&mut self, params: ast::Params) {
        for param in params.children() {
            if let Some(hint) = param.hint() {
                self.visit(hint.to_untyped());
            }
            if let ast::Param::Named(named) = param {
                self.visit(named.expr().to_untyped());
            }
        }
    }

    /// Visits the body of a type or enum definition. It sees the type under
    /// its name, and its bindings are members of the type, so they are never
    /// reported as unused.
    fn visit_body(&mut self, name: ast::Ident, body: Option<ast::CodeBlock>) {
        let Some(body) = body else { return };
        self.enter();
        self.define(name, Kind::Other);
        self.visit(body.body().to_untyped());
        self.scopes.pop();
    }

    fn enter(&mut self) {
        self.scopes.push(vec![]);
    }

    fn exit(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            self.resolution
                .unused
                .extend(scope.into_iter().filter(|def| !def.used));
        }
    }

    fn define_all(&mut self, pattern: ast::Pattern, kind: Kind) {
        for ident in pattern.bindings() {
            self.define(ident, kind);
        }
    }

    fn define(&mut self, ident: ast::Ident, kind: Kind) {
        self.push(ident.get().clone(), ident.span(), kind);
    }

    fn push(&mut self, name: EcoString, span: Span, kind: Kind) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(Definition { name, span, kind, private: false, used: false });
        }
    }

    /// Marks the innermost definition of a name as used. Returns whether
    /// there is one.
    fn refer(&mut self, name: &str) -> bool {
        let found = self
            .scopes
            .iter_mut()
            .rev()
            .find_map(|scope| scope.iter_mut().rev().find(|def| def.name == name));
        match found {
            Some(def) => {
                def.used = true;
                true
            }
            None => {
                if self.groups > 0 {
                    self.misses.push(name.into());
                }
                false
            }
        }
    }
}
