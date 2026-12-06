use ecow::{EcoString, eco_format};
use rustc_hash::FxHashMap;
use typst_library::diag::SourceDiagnostic;
use typst_syntax::SyntaxNode;
use typst_syntax::ast::{self, AstNode, BinOp, UnOp};

use crate::File;

pub const DOCS: &str = "\
A field access, method call, arithmetic operation, or comparison on a value \
that may be `none`.

A value may be `none` if it comes from a parameter or variable declared with \
an optional type like `int?`, or from an optional access like `x?.y`. Such a \
use fails when the value is `none`. Check `x != none` or `x is T` first, \
access fields with `?.`, or provide a default with `??`.";

/// Reports uses of values that may be `none`.
///
/// The check walks the file in evaluation order and tracks which variables may
/// hold `none`. Conditions narrow variables in the branches they guard, and a
/// branch that always returns narrows the code after it.
pub fn check(file: &File, sink: &mut Vec<SourceDiagnostic>) {
    // Without an optional type or access, no value is known to be optional.
    let text = file.source.text();
    if !text.contains('?') && !text.contains("none") {
        return;
    }
    let mut walker = Walker {
        names: vec![],
        maybe: vec![],
        index: FxHashMap::default(),
        frames: vec![],
        jumps: vec![],
        report: true,
        sink,
    };
    walker.node(file.source.root());
}

/// Whether an expression's value may be `none`.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum Null {
    /// The value may be `none`.
    Maybe,
    /// The value is never `none`, like a literal.
    Never,
    /// Nothing is known about the value.
    Unknown,
}

/// The variables that a condition proves not to be `none`.
#[derive(Debug, Default)]
struct Facts {
    /// The variables that are not `none` if the condition is true.
    yes: Vec<EcoString>,
    /// The variables that are not `none` if the condition is false.
    no: Vec<EcoString>,
}

impl Facts {
    fn swap(self) -> Self {
        Self { yes: self.no, no: self.yes }
    }
}

/// How a value that may be `none` is used.
#[derive(Debug, Copy, Clone)]
enum Use {
    Field,
    Method,
    Arithmetic,
}

/// For each tracked variable, whether it may be `none`.
type State = Vec<bool>;

/// Walks a syntax tree and tracks which variables may be `none`.
struct Walker<'s> {
    /// The defined variables, innermost last, and whether each was declared
    /// with an optional type.
    names: Vec<(EcoString, bool)>,
    /// Whether each variable in `names` may currently be `none`.
    maybe: State,
    /// The positions of each name in `names`, innermost last.
    index: FxHashMap<EcoString, Vec<usize>>,
    /// The length of `names` at the start of each scope.
    frames: Vec<usize>,
    /// For each loop, the states at its `break` and `continue` expressions.
    jumps: Vec<Vec<State>>,
    /// Whether to report findings. Loop bodies are walked once silently to
    /// find what may be `none` in later iterations.
    report: bool,
    sink: &'s mut Vec<SourceDiagnostic>,
}

impl Walker<'_> {
    fn node(&mut self, node: &SyntaxNode) {
        match node.cast::<ast::Expr>() {
            Some(expr) => {
                self.expr(expr);
            }
            None => {
                for child in node.children() {
                    self.node(child);
                }
            }
        }
    }

    fn children(&mut self, expr: ast::Expr) {
        for child in expr.to_untyped().children() {
            self.node(child);
        }
    }

    fn expr(&mut self, expr: ast::Expr) -> Null {
        match expr {
            ast::Expr::Ident(ident) => {
                if self.lookup(ident.get()).is_some_and(|i| self.maybe[i]) {
                    Null::Maybe
                } else {
                    Null::Unknown
                }
            }
            _ if is_literal(expr) => {
                self.children(expr);
                Null::Never
            }
            ast::Expr::CodeBlock(_) | ast::Expr::ContentBlock(_) => {
                self.block(expr);
                if matches!(expr, ast::Expr::ContentBlock(_)) {
                    Null::Never
                } else {
                    Null::Unknown
                }
            }
            ast::Expr::Parenthesized(paren) => self.expr(paren.expr()),
            ast::Expr::FieldAccess(_) | ast::Expr::FuncCall(_) => self.postfix(expr).0,
            ast::Expr::Unary(unary) => self.unary(unary),
            ast::Expr::Binary(binary) => self.binary(binary),
            ast::Expr::Closure(closure) => {
                self.closure(closure);
                Null::Never
            }
            ast::Expr::LetBinding(binding) => {
                self.let_binding(binding);
                Null::Unknown
            }
            ast::Expr::DestructAssignment(assign) => {
                self.expr(assign.value());
                for ident in assign.pattern().bindings() {
                    self.assign(ident.get(), Null::Unknown);
                }
                Null::Unknown
            }
            ast::Expr::Contextual(contextual) => {
                // Like a closure, the body captures the current values.
                let saved = self.maybe.clone();
                self.scoped(|w| w.expr(contextual.body()));
                self.maybe = saved;
                Null::Never
            }
            ast::Expr::Conditional(conditional) => {
                self.conditional(conditional);
                Null::Unknown
            }
            ast::Expr::Match(expr) => {
                self.match_expr(expr);
                Null::Unknown
            }
            ast::Expr::Try(expr) => {
                let start = self.maybe.clone();
                let body = self.branch(|w| w.expr(expr.body()));
                // The body may fail anywhere, so the catch body starts from
                // what was true before or after it.
                self.join(&start);
                let catch = self.branch(|w| {
                    if let Some(ident) = expr.binding() {
                        w.define(ident.get(), false, false);
                    }
                    w.expr(expr.catch_body())
                });
                self.merge(start, [(body, expr.body()), (catch, expr.catch_body())]);
                Null::Unknown
            }
            ast::Expr::WhileLoop(expr) => {
                self.while_loop(expr);
                Null::Unknown
            }
            ast::Expr::ForLoop(expr) => {
                self.expr(expr.iterable());
                let body = expr.body();
                let jumps = self.repeat(body, |w| {
                    w.scoped(|w| {
                        for ident in expr.pattern().bindings() {
                            w.define(ident.get(), false, false);
                        }
                        w.expr(body);
                    });
                });
                for state in &jumps {
                    self.join(state);
                }
                Null::Unknown
            }
            ast::Expr::LoopBreak(_) | ast::Expr::LoopContinue(_) => {
                let state = self.maybe.clone();
                if let Some(jumps) = self.jumps.last_mut() {
                    jumps.push(state);
                }
                Null::Unknown
            }
            ast::Expr::FuncReturn(ret) => {
                if let Some(body) = ret.body() {
                    self.expr(body);
                }
                Null::Unknown
            }
            // Types only contain names, which can't be `none`.
            ast::Expr::OptionalType(_) | ast::Expr::FuncType(_) => Null::Never,
            _ => {
                self.children(expr);
                Null::Unknown
            }
        }
    }

    /// Walks a field access or call and returns its nullness and whether it
    /// is part of an optional chain like `a?.b.c`, which skips the rest of
    /// the chain if a link is `none`.
    fn postfix(&mut self, expr: ast::Expr) -> (Null, bool) {
        match expr {
            ast::Expr::FieldAccess(access) => self.access(access, Use::Field),
            ast::Expr::FuncCall(call) => {
                let (_, chained) = match call.callee() {
                    ast::Expr::FieldAccess(access) => self.access(access, Use::Method),
                    callee => (self.expr(callee), false),
                };
                for arg in call.args().items() {
                    self.node(arg.to_untyped());
                }
                self.assertion(call);
                if chained { (Null::Maybe, true) } else { (Null::Unknown, false) }
            }
            _ => (self.expr(expr), false),
        }
    }

    fn access(&mut self, access: ast::FieldAccess, usage: Use) -> (Null, bool) {
        let target = access.target();
        let (null, chained) = match target {
            ast::Expr::FieldAccess(_) | ast::Expr::FuncCall(_) => self.postfix(target),
            _ => (self.expr(target), false),
        };
        if access.optional() || chained {
            return (Null::Maybe, true);
        }
        self.flag(target, null, usage);
        (Null::Unknown, false)
    }

    /// Narrows the variables that a passed `assert(..)` or
    /// `assert.ne(x, none)` proves not to be `none`.
    fn assertion(&mut self, call: ast::FuncCall) {
        let mut args = call.args().items().filter_map(|arg| match arg {
            ast::Arg::Pos(expr) => Some(expr),
            _ => None,
        });
        let facts = match call.callee() {
            ast::Expr::Ident(ident) if ident.as_str() == "assert" => {
                args.next().map(atom_facts)
            }
            ast::Expr::FieldAccess(access)
                if access.field().as_str() == "ne"
                    && matches!(access.target(), ast::Expr::Ident(i) if i.as_str() == "assert") =>
            {
                match (args.next(), args.next()) {
                    (Some(ast::Expr::Ident(x)), Some(ast::Expr::None(_)))
                    | (Some(ast::Expr::None(_)), Some(ast::Expr::Ident(x))) => {
                        Some(Facts { yes: vec![x.get().clone()], no: vec![] })
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(facts) = facts {
            self.narrow(&facts.yes);
        }
    }

    fn unary(&mut self, unary: ast::Unary) -> Null {
        match unary.op() {
            UnOp::Not => {
                self.cond(ast::Expr::Unary(unary));
                Null::Never
            }
            UnOp::Pos | UnOp::Neg => {
                let null = self.expr(unary.expr());
                self.flag(unary.expr(), null, Use::Arithmetic);
                Null::Never
            }
        }
    }

    fn binary(&mut self, binary: ast::Binary) -> Null {
        let (lhs, rhs) = (binary.lhs(), binary.rhs());
        match binary.op() {
            BinOp::And | BinOp::Or => {
                self.cond(ast::Expr::Binary(binary));
                Null::Never
            }
            BinOp::Assign => {
                let null = self.expr(rhs);
                match lhs {
                    ast::Expr::Ident(ident) => {
                        // Assigning `none` to a variable declared as optional
                        // makes it `none`. Other values are assumed to fit.
                        let none = matches!(rhs, ast::Expr::None(_))
                            && self.lookup(ident.get()).is_some_and(|i| self.names[i].1);
                        self.assign(ident.get(), if none { Null::Maybe } else { null });
                    }
                    _ => {
                        self.expr(lhs);
                    }
                }
                Null::Never
            }
            BinOp::AddAssign => {
                let target = self.expr(lhs);
                let value = self.expr(rhs);
                // As `none + x` is `x`, the sum may only be `none` if both
                // summands may be.
                if let ast::Expr::Ident(ident) = lhs {
                    let both = target == Null::Maybe && value == Null::Maybe;
                    self.assign(
                        ident.get(),
                        if both { Null::Maybe } else { Null::Never },
                    );
                }
                Null::Never
            }
            BinOp::SubAssign | BinOp::MulAssign | BinOp::DivAssign => {
                let target = self.expr(lhs);
                let value = self.expr(rhs);
                self.flag(lhs, target, Use::Arithmetic);
                self.flag(rhs, value, Use::Arithmetic);
                if let ast::Expr::Ident(ident) = lhs {
                    self.assign(ident.get(), Null::Never);
                }
                Null::Never
            }
            BinOp::Add => {
                let a = self.expr(lhs);
                let b = self.expr(rhs);
                if a == Null::Maybe && b == Null::Maybe {
                    Null::Maybe
                } else {
                    Null::Unknown
                }
            }
            BinOp::Sub
            | BinOp::Mul
            | BinOp::Div
            | BinOp::Lt
            | BinOp::Leq
            | BinOp::Gt
            | BinOp::Geq => {
                let a = self.expr(lhs);
                self.flag(lhs, a, Use::Arithmetic);
                let b = self.expr(rhs);
                self.flag(rhs, b, Use::Arithmetic);
                Null::Never
            }
            BinOp::Coalesce => {
                self.expr(lhs);
                if self.expr(rhs) == Null::Maybe { Null::Maybe } else { Null::Unknown }
            }
            BinOp::Is | BinOp::IsNot => {
                self.expr(lhs);
                Null::Never
            }
            _ => {
                self.expr(lhs);
                self.expr(rhs);
                Null::Unknown
            }
        }
    }

    /// Walks a condition and returns what it proves. The right-hand side of
    /// `and` and `or` is walked with what the left-hand side proves.
    fn cond(&mut self, expr: ast::Expr) -> Facts {
        match expr {
            ast::Expr::Parenthesized(paren) => self.cond(paren.expr()),
            ast::Expr::Unary(unary) if unary.op() == UnOp::Not => {
                self.cond(unary.expr()).swap()
            }
            ast::Expr::Binary(binary) if binary.op() == BinOp::And => {
                let lhs = self.cond(binary.lhs());
                let saved = self.narrow(&lhs.yes);
                let rhs = self.cond(binary.rhs());
                self.restore(saved);
                Facts {
                    yes: union(lhs.yes, rhs.yes),
                    no: intersection(lhs.no, &rhs.no),
                }
            }
            ast::Expr::Binary(binary) if binary.op() == BinOp::Or => {
                let lhs = self.cond(binary.lhs());
                let saved = self.narrow(&lhs.no);
                let rhs = self.cond(binary.rhs());
                self.restore(saved);
                Facts {
                    yes: intersection(lhs.yes, &rhs.yes),
                    no: union(lhs.no, rhs.no),
                }
            }
            _ => {
                self.expr(expr);
                atom_facts(expr)
            }
        }
    }

    fn conditional(&mut self, conditional: ast::Conditional) {
        let condition = conditional.condition();
        let unwrap = conditional.unwrap();
        let facts = if unwrap.is_some() {
            self.expr(condition);
            Facts::default()
        } else {
            self.cond(condition)
        };
        let start = self.maybe.clone();

        let if_body = conditional.if_body();
        self.narrow(&facts.yes);
        let then = self.branch(|w| {
            if let Some(unwrap) = unwrap {
                w.define(unwrap.binding().get(), false, false);
            }
            for ident in ast::condition_patterns(condition)
                .into_iter()
                .flat_map(ast::Pattern::bindings)
            {
                w.define(ident.get(), false, false);
            }
            w.expr(if_body);
        });

        self.maybe = start.clone();
        self.narrow(&facts.no);
        match conditional.else_body() {
            Some(else_body) => {
                let other = self.branch(|w| w.expr(else_body));
                self.merge(start, [(then, if_body), (other, else_body)]);
            }
            None => {
                if !diverges(if_body) {
                    join(&mut self.maybe, &then);
                }
            }
        }
    }

    fn match_expr(&mut self, expr: ast::MatchExpr) {
        let scrutinee = expr.scrutinee();
        let maybe =
            scrutinee.is_some_and(|scrutinee| self.expr(scrutinee) == Null::Maybe);
        let name = match scrutinee {
            Some(ast::Expr::Ident(ident)) => Some(ident.get().clone()),
            _ => None,
        };
        let start = self.maybe.clone();
        let mut ends = vec![];
        let mut seen_none = false;
        for arm in expr.arms() {
            self.maybe = start.clone();
            if scrutinee.is_none() {
                let end = self.branch(|w| {
                    let facts = arm.condition().map(|c| w.cond(c)).unwrap_or_default();
                    w.narrow(&facts.yes);
                    w.expr(arm.body());
                });
                ends.push((end, arm.body()));
                continue;
            }
            let pattern = arm.pattern();
            if let Some(name) = &name
                && (seen_none || excludes_none(pattern))
            {
                self.narrow(std::slice::from_ref(name));
            }
            let bare = matches!(pattern, ast::Pattern::Normal(ast::Expr::Ident(_)));
            let end = self.branch(|w| {
                for ident in pattern.bindings() {
                    w.define(ident.get(), false, bare && maybe && !seen_none);
                }
                let facts = arm.guard().map(|guard| w.cond(guard)).unwrap_or_default();
                w.narrow(&facts.yes);
                w.expr(arm.body());
            });
            ends.push((end, arm.body()));
            seen_none |= arm.guard().is_none() && matches_none(pattern);
        }
        if ends.is_empty() {
            self.maybe = start;
        } else {
            self.merge(start, ends);
        }
    }

    fn while_loop(&mut self, expr: ast::WhileLoop) {
        let condition = expr.condition();
        let body = expr.body();
        let mut no = vec![];
        let exit = self.repeat(body, |w| {
            let facts = w.cond(condition);
            w.narrow(&facts.yes);
            w.scoped(|w| w.expr(body));
            no = facts.no;
        });
        // The loop ends when the condition is false, or at a `break`.
        self.narrow(&no);
        for state in exit {
            join(&mut self.maybe, &state);
        }
    }

    /// Walks a loop body twice: once silently to find what may be `none`
    /// after an iteration, then for real from there. Leaves the state after
    /// the loop's last iteration and returns the states at its jumps.
    fn repeat(&mut self, body: ast::Expr, mut walk: impl FnMut(&mut Self)) -> Vec<State> {
        let start = self.maybe.clone();
        if self.report {
            self.report = false;
            self.jumps.push(vec![]);
            walk(self);
            let jumps = self.jumps.pop().unwrap_or_default();
            if diverges(body) {
                self.maybe = start.clone();
            }
            join(&mut self.maybe, &start);
            for state in &jumps {
                join(&mut self.maybe, state);
            }
            self.report = true;
        }
        let head = self.maybe.clone();
        self.jumps.push(vec![]);
        walk(self);
        let jumps = self.jumps.pop().unwrap_or_default();
        if diverges(body) {
            self.maybe = head.clone();
        }
        join(&mut self.maybe, &head);
        join(&mut self.maybe, &start);
        jumps
    }

    fn closure(&mut self, closure: ast::Closure) {
        for param in closure.params().children() {
            if let ast::Param::Named(named) = param {
                self.expr(named.expr());
            }
        }
        // The body runs later, but it sees the values captured now.
        let saved = self.maybe.clone();
        self.jumps.push(vec![]);
        self.scoped(|w| {
            if let Some(name) = closure.name() {
                w.define(name.get(), false, false);
            }
            for param in closure.params().children() {
                match param {
                    ast::Param::Pos(pattern) => w.define_pattern(pattern, Null::Unknown),
                    ast::Param::Named(named) => {
                        let optional = named.hint().is_some_and(declares_none);
                        w.define(named.name().get(), optional, optional);
                    }
                    ast::Param::Spread(spread) => {
                        if let Some(ident) = spread.sink_ident() {
                            w.define(ident.get(), false, false);
                        }
                    }
                }
            }
            w.expr(closure.body());
        });
        self.jumps.pop();
        self.maybe = saved;
    }

    fn let_binding(&mut self, binding: ast::LetBinding) {
        let null = binding.init().map_or(Null::Unknown, |init| self.expr(init));
        match binding.kind() {
            ast::LetBindingKind::Normal(pattern) => self.define_pattern(pattern, null),
            ast::LetBindingKind::Closure(ident) => self.define(ident.get(), false, false),
        }
    }

    /// Defines the names a pattern binds to a value with the given nullness.
    fn define_pattern(&mut self, pattern: ast::Pattern, null: Null) {
        let (ident, optional) = match pattern {
            ast::Pattern::Normal(ast::Expr::Ident(ident)) => (ident, false),
            ast::Pattern::Typed(typed) => match typed.pattern() {
                ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
                    (ident, declares_none(typed.hint()))
                }
                inner => return self.define_pattern(inner, Null::Unknown),
            },
            _ => {
                for ident in pattern.bindings() {
                    self.define(ident.get(), false, false);
                }
                return;
            }
        };
        let maybe = match null {
            Null::Maybe => true,
            Null::Never => false,
            Null::Unknown => optional,
        };
        self.define(ident.get(), optional, maybe);
    }

    /// Walks a code or content block in its own scope.
    fn block(&mut self, expr: ast::Expr) {
        self.scoped(|w| w.children(expr));
    }

    /// Reports a use of a value that may be `none`.
    fn flag(&mut self, target: ast::Expr, null: Null, usage: Use) {
        if null != Null::Maybe {
            return;
        }
        let name = match target {
            ast::Expr::Ident(ident) => Some(ident.get().clone()),
            _ => None,
        };
        if self.report {
            let message = match &name {
                Some(name) => eco_format!("`{name}` may be none"),
                None => "this value may be none".into(),
            };
            let hint = match usage {
                Use::Field => {
                    "check that it is not `none` first, or access the field with `?.`"
                }
                Use::Method => {
                    "check that it is not `none` first, or call the method with `?.`"
                }
                Use::Arithmetic => {
                    "check that it is not `none` first, or provide a default with `??`"
                }
            };
            self.sink
                .push(SourceDiagnostic::warning(target.span(), message).with_hint(hint));
        }
        // Report each variable only once until it may be `none` again.
        if let Some(name) = name {
            self.narrow(&[name]);
        }
    }

    /// Walks something in its own scope.
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.frames.push(self.names.len());
        let output = f(self);
        let start = self.frames.pop().unwrap_or_default();
        for (name, _) in self.names.drain(start..) {
            if let Some(positions) = self.index.get_mut(&name) {
                positions.pop();
            }
        }
        self.maybe.truncate(start);
        output
    }

    /// Walks a branch in its own scope and returns the state at its end. The
    /// caller restores or merges the state.
    fn branch<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> State {
        self.scoped(f);
        self.maybe.clone()
    }

    /// Sets the state to the union of the ends of the branches that don't
    /// always exit. If all exit, the code after them is unreachable.
    fn merge<'a>(
        &mut self,
        start: State,
        ends: impl IntoIterator<Item = (State, ast::Expr<'a>)>,
    ) {
        let mut merged: Option<State> = None;
        for (end, body) in ends {
            if diverges(body) {
                continue;
            }
            match &mut merged {
                Some(state) => join(state, &end),
                None => merged = Some(end),
            }
        }
        self.maybe = merged.unwrap_or(start);
    }

    fn join(&mut self, other: &State) {
        join(&mut self.maybe, other);
    }

    fn define(&mut self, name: &EcoString, optional: bool, maybe: bool) {
        self.index.entry(name.clone()).or_default().push(self.names.len());
        self.names.push((name.clone(), optional));
        self.maybe.push(maybe);
    }

    fn lookup(&self, name: &str) -> Option<usize> {
        self.index.get(name)?.last().copied()
    }

    /// Sets whether a variable may be `none` after an assignment.
    fn assign(&mut self, name: &EcoString, null: Null) {
        if let Some(i) = self.lookup(name) {
            self.maybe[i] = null == Null::Maybe;
        }
    }

    /// Marks the variables as not `none` and returns their previous state.
    fn narrow(&mut self, names: &[EcoString]) -> Vec<(usize, bool)> {
        let mut saved = vec![];
        for name in names {
            if let Some(i) = self.lookup(name) {
                saved.push((i, self.maybe[i]));
                self.maybe[i] = false;
            }
        }
        saved
    }

    fn restore(&mut self, saved: Vec<(usize, bool)>) {
        for (i, maybe) in saved.into_iter().rev() {
            if let Some(slot) = self.maybe.get_mut(i) {
                *slot = maybe;
            }
        }
    }
}

/// What a condition without `and`, `or`, or `not` proves.
fn atom_facts(expr: ast::Expr) -> Facts {
    let ast::Expr::Binary(binary) = expr else { return Facts::default() };
    let (lhs, rhs) = (binary.lhs(), binary.rhs());
    match binary.op() {
        op @ (BinOp::Eq | BinOp::Neq) => {
            let ((subject, of_type), other) = match (subject(lhs), subject(rhs)) {
                (Some(subject), _) => (subject, rhs),
                (None, Some(subject)) => (subject, lhs),
                (None, None) => return Facts::default(),
            };
            let facts = match other {
                // `x != none` proves `x` when true.
                ast::Expr::None(_) => Facts { yes: vec![], no: vec![subject] },
                // `x == 1` and `type(x) == int` prove `x` when true.
                other if is_literal(other) || (of_type && !is_none_type(other)) => {
                    Facts { yes: vec![subject], no: vec![] }
                }
                _ => return Facts::default(),
            };
            if op == BinOp::Eq { facts } else { facts.swap() }
        }
        op @ (BinOp::Is | BinOp::IsNot) => {
            let ast::Expr::Ident(ident) = lhs else { return Facts::default() };
            let name = vec![ident.get().clone()];
            let facts = if binary.pattern().is_none() && covers_none(rhs) {
                Facts { yes: vec![], no: name }
            } else {
                Facts { yes: name, no: vec![] }
            };
            if op == BinOp::Is { facts } else { facts.swap() }
        }
        _ => Facts::default(),
    }
}

/// The variable that an equality tests, and whether its type is tested:
/// `x` or `type(x)`.
fn subject(expr: ast::Expr) -> Option<(EcoString, bool)> {
    match expr {
        ast::Expr::Ident(ident) => Some((ident.get().clone(), false)),
        ast::Expr::FuncCall(call) if matches!(call.callee(), ast::Expr::Ident(f) if f.as_str() == "type") =>
        {
            let mut args = call.args().items();
            match (args.next(), args.next()) {
                (Some(ast::Arg::Pos(ast::Expr::Ident(ident))), None) => {
                    Some((ident.get().clone(), true))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a type test's right-hand side may be the type of `none`.
fn is_none_type(expr: ast::Expr) -> bool {
    match expr {
        ast::Expr::FuncCall(call) => {
            matches!(call.callee(), ast::Expr::Ident(f) if f.as_str() == "type")
        }
        _ => false,
    }
}

/// Whether an expression is a literal other than `none`.
fn is_literal(expr: ast::Expr) -> bool {
    matches!(
        expr,
        ast::Expr::Int(_)
            | ast::Expr::Float(_)
            | ast::Expr::Numeric(_)
            | ast::Expr::Str(_)
            | ast::Expr::InterpolatedStr(_)
            | ast::Expr::Bool(_)
            | ast::Expr::Auto(_)
            | ast::Expr::Label(_)
            | ast::Expr::Array(_)
            | ast::Expr::Dict(_)
    )
}

/// Whether a type hint allows `none`: `none`, `int?`, or `int | none`.
fn declares_none(hint: ast::Expr) -> bool {
    match hint {
        ast::Expr::None(_) | ast::Expr::OptionalType(_) => true,
        ast::Expr::Parenthesized(paren) => declares_none(paren.expr()),
        ast::Expr::Binary(binary) if binary.op() == BinOp::Union => {
            declares_none(binary.lhs()) || declares_none(binary.rhs())
        }
        _ => false,
    }
}

/// Whether the right-hand side of `is` matches `none`.
fn covers_none(expr: ast::Expr) -> bool {
    declares_none(expr)
        || matches!(expr, ast::Expr::Ident(ident) if ident.as_str() == "any")
}

/// Whether a match arm's pattern matches only values that are not `none`.
fn excludes_none(pattern: ast::Pattern) -> bool {
    match pattern {
        ast::Pattern::Destructuring(_)
        | ast::Pattern::Constructor(_)
        | ast::Pattern::Range(_) => true,
        ast::Pattern::Typed(typed) => !covers_none(typed.hint()),
        ast::Pattern::Normal(expr) => is_literal(expr),
        ast::Pattern::Parenthesized(paren) => excludes_none(paren.pattern()),
        ast::Pattern::Or(or) => or.alternatives().all(excludes_none),
        ast::Pattern::Placeholder(_) => false,
    }
}

/// Whether a match arm's pattern matches `none`.
fn matches_none(pattern: ast::Pattern) -> bool {
    match pattern {
        ast::Pattern::Normal(ast::Expr::None(_)) => true,
        ast::Pattern::Parenthesized(paren) => matches_none(paren.pattern()),
        ast::Pattern::Or(or) => or.alternatives().any(matches_none),
        _ => false,
    }
}

/// Whether an expression always exits its block, so that the code after it
/// doesn't run.
fn diverges(expr: ast::Expr) -> bool {
    match expr {
        ast::Expr::FuncReturn(_)
        | ast::Expr::LoopBreak(_)
        | ast::Expr::LoopContinue(_) => true,
        ast::Expr::FuncCall(call) => {
            matches!(call.callee(), ast::Expr::Ident(f) if f.as_str() == "panic")
        }
        ast::Expr::CodeBlock(block) => block.body().exprs().any(diverges),
        ast::Expr::ContentBlock(block) => block.body().exprs().any(diverges),
        ast::Expr::Parenthesized(paren) => diverges(paren.expr()),
        ast::Expr::Conditional(conditional) => conditional
            .else_body()
            .is_some_and(|other| diverges(conditional.if_body()) && diverges(other)),
        _ => false,
    }
}

/// Merges another state into a state: a variable may be `none` if it may be
/// in either.
fn join(state: &mut State, other: &State) {
    for (maybe, other) in state.iter_mut().zip(other) {
        *maybe |= other;
    }
}

fn union(mut a: Vec<EcoString>, b: Vec<EcoString>) -> Vec<EcoString> {
    a.extend(b);
    a
}

fn intersection(a: Vec<EcoString>, b: &[EcoString]) -> Vec<EcoString> {
    a.into_iter().filter(|name| b.contains(name)).collect()
}
