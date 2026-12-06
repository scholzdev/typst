//! Lets function definitions that directly follow each other call each other.

use ecow::eco_format;
use typst_library::World;
use typst_library::diag::HintedString;
use typst_library::foundations::{
    Binding, Capturer, ClosureGroup, ClosureNode, Func, Value, WorldBindingExt,
};
use typst_syntax::SyntaxKind;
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
            let private = vm.scopes.top.get(name).is_some_and(Binding::is_private);
            let binding = vm
                .scopes
                .top
                .bind(name.get().clone(), Binding::new(group.member(i), name.span()));
            if private {
                binding.make_private();
            }
        }
    }
}

/// Adds hints to an `unknown variable` error if the variable is defined
/// further down in a block around its use.
#[cold]
pub fn hint_later_definition(
    vm: &Vm,
    ident: ast::Ident,
    mut error: HintedString,
) -> HintedString {
    if vm.scopes.get_binding(ident.get()).is_ok() {
        return error;
    }

    let Some(source) = ident.span().id().and_then(|id| vm.world().source(id).ok()) else {
        return error;
    };
    let Some(mut node) = source.find(ident.span()) else { return error };

    while let Some(parent) = node.parent().cloned() {
        if let Some(def) = parent.cast::<ast::TypeDef>()
            && node.kind() == SyntaxKind::CodeBlock
            && def.params().children().any(|param| match param {
                ast::Param::Pos(pattern) => {
                    pattern.bindings().iter().any(|name| name.get() == ident.get())
                }
                ast::Param::Named(named) => named.name().get() == ident.get(),
                ast::Param::Spread(_) => false,
            })
        {
            error.hint(eco_format!(
                "`{}` is a field of `{}`, not a variable",
                ident.get(),
                def.name().get(),
            ));
            error.hint(if def.is_record() {
                eco_format!(
                    "read it from the record a method takes, as in `p.{}`",
                    ident.get()
                )
            } else {
                eco_format!("read it from the instance, as in `it.{}`", ident.get())
            });
            return error;
        }
        if matches!(parent.kind(), SyntaxKind::Code | SyntaxKind::Markup) {
            let mut sibling = node.next_sibling();
            while let Some(next) = sibling {
                let declared = match next.cast::<ast::Expr>() {
                    Some(ast::Expr::TypeDef(def)) => Some(def.name()),
                    Some(ast::Expr::EnumDef(def)) => Some(def.name()),
                    _ => None,
                };
                if declared.is_some_and(|name| name.get() == ident.get()) {
                    let line = source.lines().byte_to_line(next.offset()).unwrap_or(0);
                    error.hint(eco_format!(
                        "`{}` is only declared later, on line {}",
                        ident.get(),
                        line + 1,
                    ));
                    error.hint(
                        "code above a type's declaration can refer to it only below \
                         the definitions and imports that the type uses",
                    );
                    return error;
                }
                if let Some(binding) = next.cast::<ast::LetBinding>()
                    && binding
                        .kind()
                        .bindings()
                        .iter()
                        .any(|name| name.get() == ident.get())
                {
                    let line = source.lines().byte_to_line(next.offset()).unwrap_or(0);
                    error.hint(eco_format!(
                        "`{}` is only defined later, on line {}",
                        ident.get(),
                        line + 1,
                    ));
                    // In the same group, the name was used in a default or
                    // type hint, which are evaluated on definition.
                    let group = ast::function_group(
                        parent
                            .get()
                            .children()
                            .skip(node.index())
                            .filter_map(|n| n.cast()),
                    );
                    if is_function_definition(node.cast())
                        && is_function_definition(next.cast())
                        && group.iter().all(|name| name.get() != ident.get())
                    {
                        error.hint(
                            "function definitions that directly follow each other \
                             can call each other",
                        );
                    }
                    return error;
                }
                sibling = next.next_sibling();
            }
        }
        node = parent;
    }

    error
}

/// Whether this is a `let f(..) = ..` binding.
fn is_function_definition(binding: Option<ast::LetBinding>) -> bool {
    binding
        .is_some_and(|binding| matches!(binding.kind(), ast::LetBindingKind::Closure(_)))
}
