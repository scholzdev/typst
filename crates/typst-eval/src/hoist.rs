//! Lets function definitions that directly follow each other call each other.

use typst_library::foundations::{
    Binding, Capturer, ClosureGroup, ClosureNode, Func, Value, WorldBindingExt,
};
use typst_syntax::ast::{self, AstNode};

use crate::{CapturesVisitor, Vm};

/// Tracks the group of function definitions a block is evaluating.
#[derive(Default)]
pub struct Hoister<'a> {
    /// The names of the group's functions.
    names: Vec<ast::Ident<'a>>,
    /// How many of them are defined so far.
    defined: usize,
}

impl<'a> Hoister<'a> {
    /// Notes that `expr` was evaluated, where `rest` holds the expressions that
    /// follow it in its block. Once a group's last function is defined, links
    /// the group's functions to each other.
    pub fn evaluated(
        &mut self,
        vm: &mut Vm,
        expr: ast::Expr<'a>,
        rest: impl Iterator<Item = ast::Expr<'a>>,
    ) {
        let ast::Expr::LetBinding(binding) = expr else { return };
        if !matches!(binding.kind(), ast::LetBindingKind::Closure(_)) {
            return;
        }

        if self.names.is_empty() {
            self.names = ast::function_group(std::iter::once(expr).chain(rest));
            self.defined = 0;
        }

        self.defined += 1;
        if self.defined == self.names.len() {
            let names = std::mem::take(&mut self.names);
            if names.len() > 1 {
                link(vm, &names);
            }
        }
    }
}

/// Redefines the functions of a group that call other functions of it, so
/// that they find them when called.
///
/// A function calls a later one if it refers to its name and the name meant
/// nothing where the function was defined. A name that did mean something
/// keeps its meaning, so that documents written before groups existed behave
/// as before.
fn link(vm: &mut Vm, names: &[ast::Ident]) {
    let Some(funcs) = names
        .iter()
        .map(|name| {
            let guard = vm.engine.world.silent_binding_guard();
            match vm.scopes.top.get(name)?.read(guard).ok()? {
                Value::Func(func) if func.as_closure().is_some() => Some(func.clone()),
                _ => None,
            }
        })
        .collect::<Option<Vec<Func>>>()
    else {
        return;
    };

    let mut links = Vec::with_capacity(funcs.len());
    let mut linked = vec![false; funcs.len()];
    for (i, func) in funcs.iter().enumerate() {
        let closure = func.as_closure().unwrap();
        let ClosureNode::Closure(node) = &closure.node else { return };
        let mut visitor = CapturesVisitor::new(None, Capturer::Function);
        visitor.visit(node);
        let free = visitor.finish();

        // An earlier function was captured as defined, so it only needs to be
        // replaced if it calls into the group itself.
        let calls: Vec<usize> = names
            .iter()
            .enumerate()
            .filter(|&(j, name)| {
                j != i
                    && free.get(name).is_some()
                    && if j < i {
                        linked[j]
                    } else {
                        closure.captured.get(name).is_none()
                    }
            })
            .map(|(j, _)| j)
            .collect();
        linked[i] = !calls.is_empty();
        links.push(calls);
    }

    if !linked.contains(&true) {
        return;
    }

    let group = ClosureGroup::new(funcs, links);
    for (i, name) in names.iter().enumerate() {
        if linked[i] {
            let binding = Binding::new(group.member(i), name.span());
            vm.scopes.top.bind(name.get().clone(), binding);
        }
    }
}
