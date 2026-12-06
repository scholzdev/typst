use ecow::{EcoString, eco_format};
use typst::foundations::{
    Array, CastInfo, ClosureNode, Dict, Func, ParamInfo, Pattern, Repr, Styles, Type,
    Value, WorldBindingExt,
};
use typst::syntax::ast::AstNode;
use typst::syntax::{Edition, LinkedNode, Span, ast};
use typst_doc::comment::{CommentStyle, DocComment};

use crate::IdeWorld;
use crate::analyze::{
    analyze_expr, analyze_expr_with_fallback, analyze_instance_types, analyze_static,
    declaration, definition, definition_body, owning_definition,
};
use crate::docs::{Docs, find_param_docs, find_value_docs};

/// The signature of a function as a call site sees it: read from the syntax of
/// its definition if it is written in Typst, else from its value.
///
/// A definition in the same file is found by syntax alone, so this also works
/// for calls in dead code.
pub struct Signature {
    /// The function's name.
    pub name: Option<EcoString>,
    /// The function, if its value is known.
    pub func: Option<Func>,
    /// The parameters, in definition order.
    pub params: Vec<SignatureParam>,
    /// The declared return type. For a type declared with `type`, this is
    /// the type itself.
    pub returns: Option<EcoString>,
    /// The function's documentation.
    pub docs: Option<Docs>,
}

/// A parameter of a [`Signature`].
pub struct SignatureParam {
    /// The parameter's name. Destructuring parameters and unnamed sinks have
    /// none.
    pub name: Option<EcoString>,
    /// Whether the parameter is positional, including a sink.
    pub positional: bool,
    /// Whether the parameter is named.
    pub named: bool,
    /// Whether the parameter collects the remaining arguments.
    pub variadic: bool,
    /// Whether the parameter must be given.
    pub required: bool,
    /// Whether a set rule can set the parameter.
    pub settable: bool,
    /// The declared type, as written in the type hint or doc comment, or the
    /// types a built-in function accepts.
    pub ty: Option<EcoString>,
    /// The default value, as written or as its representation.
    pub default: Option<EcoString>,
    /// The parameter's documentation.
    pub docs: Option<Docs>,
    /// How the function value describes the parameter, if it is known.
    pub info: Option<ParamInfo>,
    /// The span of the type hint, for a parameter declared in Typst.
    pub hint: Option<Span>,
}

/// A kind of value that a type hint accepts.
pub enum Accepted {
    /// A specific value, like a string from a union of string literals.
    Value(Value),
    /// Any value of a type.
    Type(Type),
    /// An instance of a type declared with `type`, created by calling the
    /// type under this name.
    Constructor(EcoString),
    /// A variant of an enum declared with `enum`, written as a path like
    /// `art.info`.
    Variant(EcoString),
}

impl Signature {
    /// The signature of the function that `callee` evaluates to, from its
    /// value or else from its definition in the same file. For a method call,
    /// the parameter that takes the target is left out.
    pub fn of_callee(world: &dyn IdeWorld, callee: &LinkedNode) -> Option<Self> {
        // A field that is not in the scope of its target, like `split` of a
        // string or `with` of a function, is a method.
        if let Some(ast::Expr::FieldAccess(access)) = callee.cast::<ast::Expr>() {
            let target = callee.find(access.target().span())?;
            let field = access.field();
            let scoped =
                analyze_expr_with_fallback(world, &target).is_some_and(|value| {
                    value.scope().is_some_and(|scope| scope.get(&field).is_some())
                });
            if !scoped && definition(world, callee).is_none() {
                return Self::of_method(world, &target, field.get());
            }
        }

        if let Some(value) = analyze_expr_with_fallback(world, callee) {
            return Some(Self::of_func(world, value.cast::<Func>().ok()?));
        }

        match callee.cast::<ast::Expr>()? {
            ast::Expr::Ident(ident) => {
                Self::of_declaration(world, &declaration(world, callee, ident.get())?)
            }
            // A variant with fields, like `form.kreis`.
            ast::Expr::FieldAccess(_) => {
                let span = definition(world, callee)?.span();
                let source = world.source(span.id()?).ok()?;
                Self::of_definition(
                    world,
                    &LinkedNode::new(source.root()).find(span)?,
                    None,
                )
            }
            _ => None,
        }
    }

    /// The signature of a method called on `target`, without the parameter
    /// that takes the target. Looks the method up in the scope of the type of
    /// the target's traced value, else in the bodies of the `type` declarations that
    /// the target is an instance of by syntax.
    pub fn of_method(
        world: &dyn IdeWorld,
        target: &LinkedNode,
        name: &str,
    ) -> Option<Self> {
        let mut signature = match analyze_expr(world, target).into_iter().next() {
            Some((value, _)) => {
                let elem = match &value {
                    Value::Content(content) => Some(content.elem().scope()),
                    _ => None,
                };
                let func = elem
                    .into_iter()
                    .chain([value.ty().scope()])
                    .find_map(|scope| scope.get(name))?
                    .read(world.silent_binding_guard())
                    .ok()?
                    .clone()
                    .cast::<Func>()
                    .ok()?;
                Self::of_func(world, func)
            }
            None => analyze_instance_types(world, target)
                .into_iter()
                .find_map(|span| type_def_method(world, span, name))?,
        };
        (!signature.params.is_empty()).then(|| signature.params.remove(0))?;
        Some(signature)
    }

    /// The signature of a function value.
    pub fn of_func(world: &dyn IdeWorld, func: Func) -> Self {
        let span = match (func.to_custom(), func.as_closure().map(|c| &c.node)) {
            (Some(custom), _) => custom.span(),
            (None, Some(ClosureNode::Closure(node))) => node.span(),
            _ => Span::detached(),
        };

        let defined = span.id().and_then(|id| world.source(id).ok()).and_then(|source| {
            let node = LinkedNode::new(source.root()).find(span)?;
            Self::of_definition(world, &node, Some(&func))
        });

        defined.unwrap_or_else(|| Self::of_value(world, func))
    }

    /// The signature of the function that the identifier `decl` declares, if
    /// it is a function or a type defined with `let`.
    pub fn of_declaration(world: &dyn IdeWorld, decl: &LinkedNode) -> Option<Self> {
        let parent = decl.parent()?;
        let def = match parent.cast::<ast::LetBinding>() {
            Some(binding) => parent.find(binding.init()?.span())?,
            None => parent.clone(),
        };
        let mut signature = Self::of_definition(world, &def, None)?;
        signature.name.get_or_insert_with(|| decl.get().full_text());
        Some(signature)
    }

    /// The signature from the syntax of a closure or type definition. Takes
    /// what only the value knows, like the resolved type hints, from `func`.
    fn of_definition(
        world: &dyn IdeWorld,
        node: &LinkedNode,
        func: Option<&Func>,
    ) -> Option<Self> {
        let (name, params, returns, settable) =
            if let Some(closure) = node.cast::<ast::Closure>() {
                let returns = closure.return_type().map(|ty| text(ty.expr()));
                let name = closure.name().map(|name| name.get().clone());
                (name, closure.params(), returns, false)
            } else if let Some(def) = node.cast::<ast::TypeDef>() {
                let name = def.name().get().clone();
                (Some(name.clone()), def.params(), Some(name), true)
            } else {
                // A variant with fields constructs an instance of its enum.
                let variant = node.cast::<ast::EnumVariant>()?;
                let enum_ = node.parent()?.parent()?.cast::<ast::EnumDef>()?;
                let enum_name = enum_.name().get().clone();
                let name = eco_format!("{enum_name}.{}", variant.name().get());
                (Some(name), variant.params()?, Some(enum_name), true)
            };

        // A variant has its own comment, a definition the one before its `let`.
        let comment = if node.is::<ast::EnumVariant>() {
            DocComment::collect(node, CommentStyle::Any)
        } else {
            node.parent()
                .filter(|binding| binding.is::<ast::LetBinding>())
                .and_then(|binding| DocComment::collect(binding, CommentStyle::Any))
        };
        let returns = returns.or_else(|| comment.as_ref()?.ty.clone());
        let docs = match func {
            Some(func) => find_value_docs(world, &Value::Func(func.clone())),
            None => comment
                .map(|comment| Docs::Comment { body: comment.body, signature: None }),
        };

        // Fields of a type can always be passed by name, positional parameters
        // of a function only in the fork's edition.
        let by_name = settable
            || match node.span().id() {
                Some(id) => {
                    world.source(id).is_ok_and(|source| source.edition() == Edition::Fork)
                }
                None => true,
            };
        let mut infos = func.into_iter().flat_map(|func| func.params());
        let params = params
            .children()
            .map(|param| {
                let info = infos.next();
                let linked = node.find(param.span());
                syntax_param(param, linked.as_ref(), settable, by_name, info)
            })
            .collect();

        Some(Self { name, func: func.cloned(), params, returns, docs })
    }

    /// The signature of a function that is not defined in Typst or whose
    /// definition is not available.
    fn of_value(world: &dyn IdeWorld, func: Func) -> Self {
        let params = func
            .params()
            .map(|info| SignatureParam {
                name: info.name().map(Into::into),
                positional: info.positional(),
                named: info.named(),
                variadic: info.variadic(),
                required: info.required(),
                settable: info.settable()
                    || (func.to_custom().is_some() && info.default().is_some()),
                ty: match &info {
                    ParamInfo::Native(native) => Some(cast_text(&native.input)),
                    ParamInfo::Closure(closure) => closure.v.hint().map(Repr::repr),
                    ParamInfo::Plugin => None,
                },
                default: info.default().map(|value| value.repr()),
                docs: find_param_docs(world, &info),
                info: Some(info),
                hint: None,
            })
            .collect();

        Self {
            name: func.name().map(Into::into),
            returns: func.returns().map(cast_text),
            docs: find_value_docs(world, &Value::Func(func.clone())),
            func: Some(func),
            params,
        }
    }

    /// The signature for display, like `area(b: length, h: float) -> length`.
    pub fn label(&self) -> EcoString {
        let mut label = self.name.clone().unwrap_or_default();
        label.push('(');
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                label.push_str(", ");
            }
            label.push_str(&param.label());
        }
        label.push(')');
        if let Some(returns) = &self.returns {
            label.push_str(" -> ");
            label.push_str(returns);
        }
        label
    }

    /// The detail of a completion for the function: its signature if any of
    /// it is typed, followed by the summary of its documentation.
    pub fn detail(&self) -> Option<EcoString> {
        let typed =
            self.returns.is_some() || self.params.iter().any(|param| param.ty.is_some());
        let label = typed.then(|| self.label());
        join_detail(label, self.docs.as_ref())
    }
}

impl SignatureParam {
    /// The parameter for display as it is declared, like `size: length = 1pt`,
    /// `..args`, or `_`.
    pub fn label(&self) -> EcoString {
        let mut label = EcoString::new();
        if self.variadic {
            label.push_str("..");
        } else if self.positional && self.hint.is_some() && self.name.is_some() {
            label.push_str("_ ");
        }
        label.push_str(self.name.as_deref().unwrap_or("_"));
        if let Some(ty) = &self.ty {
            label.push_str(": ");
            label.push_str(ty);
        }
        if self.named
            && let Some(default) = &self.default
        {
            label.push_str(" = ");
            label.push_str(default);
        }
        label
    }

    /// The detail of a completion for the parameter: its declaration if it
    /// has a type or default, followed by the summary of its documentation.
    pub fn detail(&self) -> Option<EcoString> {
        let declared = self.ty.is_some() || (self.named && self.default.is_some());
        join_detail(declared.then(|| self.label()), self.docs.as_ref())
    }

    /// The kinds of values the parameter's type hint accepts. Resolves the
    /// names in the hint without evaluating it if the value is not known.
    pub fn accepted(&self, world: &dyn IdeWorld) -> Vec<Accepted> {
        if let Some(ParamInfo::Closure(closure)) = &self.info
            && let Some(pattern) = closure.v.hint()
        {
            let mut accepted = vec![];
            pattern_accepted(pattern, &mut accepted);
            return accepted;
        }

        let Some(span) = self.hint else { return vec![] };
        let Some(source) = span.id().and_then(|id| world.source(id).ok()) else {
            return vec![];
        };
        let Some(hint) = LinkedNode::new(source.root()).find(span) else { return vec![] };
        let mut accepted = vec![];
        syntax_accepted(world, &hint, &mut accepted);
        accepted
    }
}

/// The signature of the function bound to `name` in the body of the type or
/// enum definition at `span`.
fn type_def_method(world: &dyn IdeWorld, span: Span, name: &str) -> Option<Signature> {
    let source = world.source(span.id()?).ok()?;
    let def = owning_definition(&LinkedNode::new(source.root()).find(span)?);
    let body = definition_body(def.get())?;
    body.body().exprs().find_map(|expr| {
        let ast::Expr::LetBinding(binding) = expr else { return None };
        let ast::Expr::Closure(closure) = binding.init()? else { return None };
        if closure.name()?.get() != name {
            return None;
        }
        Signature::of_definition(world, &def.find(closure.span())?, None)
    })
}

/// A parameter read from syntax. With `by_name`, a positional parameter can
/// also be passed by name.
fn syntax_param(
    param: ast::Param,
    linked: Option<&LinkedNode>,
    settable: bool,
    by_name: bool,
    info: Option<ParamInfo>,
) -> SignatureParam {
    let (name, positional, named, required, default) = match param {
        ast::Param::Pos(ast::Pattern::Typed(typed)) if typed.named() => {
            let name = match typed.pattern() {
                ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
                    Some(ident.get().clone())
                }
                _ => None,
            };
            (name, false, true, !typed.optional(), None)
        }
        ast::Param::Pos(mut pattern) => {
            let mut optional = false;
            if let ast::Pattern::Typed(typed) = pattern {
                pattern = typed.pattern();
                optional = matches!(typed.hint(), ast::Expr::OptionalType(_));
            }
            let name = match pattern {
                ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
                    Some(ident.get().clone())
                }
                _ => None,
            };
            let named = by_name && name.is_some();
            (name, true, named, !optional, None)
        }
        ast::Param::Named(named) => (
            Some(named.name().get().clone()),
            false,
            true,
            false,
            Some(text(named.expr())),
        ),
        ast::Param::Spread(spread) => (
            spread.sink_ident().map(|ident| ident.get().clone()),
            true,
            false,
            false,
            None,
        ),
    };

    let comment = linked.and_then(|node| DocComment::collect(node, CommentStyle::Any));
    let hint = param.hint();
    SignatureParam {
        name,
        positional,
        named,
        variadic: matches!(param, ast::Param::Spread(_)),
        required,
        settable: settable && (default.is_some() || (named && !positional && !required)),
        ty: hint.map(text).or_else(|| comment.as_ref()?.ty.clone()),
        default,
        docs: comment
            .map(|comment| Docs::Comment { body: comment.body, signature: None }),
        info,
        hint: hint.map(|hint| hint.span()),
    }
}

/// What an evaluated type hint accepts. Selectors are left out: they describe
/// content, and completing the selector itself would insert the wrong kind of
/// value.
fn pattern_accepted(pattern: &Pattern, accepted: &mut Vec<Accepted>) {
    match pattern {
        Pattern::Value(value) => accepted.push(Accepted::Value(value.clone())),
        Pattern::Type(ty) => match (ty.to_custom(), ty.to_enum()) {
            (Some(custom), _) => {
                accepted.push(Accepted::Constructor(custom.name().into()));
            }
            (_, Some(enum_)) => {
                accepted.extend(enum_.variant_values().map(|variant| match variant {
                    Value::Type(_) => Accepted::Constructor(variant.repr()),
                    _ => Accepted::Variant(variant.repr()),
                }));
            }
            _ => accepted.push(Accepted::Type(ty.clone())),
        },
        Pattern::Func(_) => accepted.push(Accepted::Type(Type::of::<Func>())),
        Pattern::Array(_) => accepted.push(Accepted::Type(Type::of::<Array>())),
        Pattern::Dict(_) => accepted.push(Accepted::Type(Type::of::<Dict>())),
        Pattern::Selector(_) => {}
        Pattern::Union(alternatives) => {
            for alternative in alternatives {
                pattern_accepted(alternative, accepted);
            }
        }
    }
}

/// What a type hint accepts, judging by its syntax. Literals stand for
/// themselves, names refer to type definitions or to imported or standard
/// library types.
fn syntax_accepted(
    world: &dyn IdeWorld,
    hint: &LinkedNode,
    accepted: &mut Vec<Accepted>,
) {
    let recurse = |accepted: &mut Vec<Accepted>, expr: ast::Expr| {
        if let Some(node) = hint.find(expr.span()) {
            syntax_accepted(world, &node, accepted);
        }
    };

    match hint.cast::<ast::Expr>() {
        Some(ast::Expr::Parenthesized(paren)) => recurse(accepted, paren.expr()),
        Some(ast::Expr::OptionalType(optional)) => {
            recurse(accepted, optional.ty());
            accepted.push(Accepted::Value(Value::None));
        }
        Some(ast::Expr::FuncType(_)) => accepted.push(Accepted::Type(Type::of::<Func>())),
        Some(ast::Expr::GenericType(generic)) => recurse(accepted, generic.base()),
        Some(ast::Expr::Binary(binary)) if binary.op() == ast::BinOp::Union => {
            recurse(accepted, binary.lhs());
            recurse(accepted, binary.rhs());
        }
        Some(ast::Expr::Ident(_) | ast::Expr::FieldAccess(_)) => {
            let path = hint.get().full_text();
            if let Some(def) = definition(world, hint) {
                match def.cast::<ast::EnumDef>() {
                    Some(def) => accepted.extend(def.variants().children().map(|v| {
                        variant_accepted(&path, v.name().get(), v.params().is_some())
                    })),
                    None => accepted.push(Accepted::Constructor(path)),
                }
                return;
            }
            match analyze_static(world, hint) {
                Some(Value::Type(ty)) if ty.to_custom().is_some() => {
                    accepted.push(Accepted::Constructor(path));
                }
                Some(Value::Type(ty)) => match ty.to_enum() {
                    Some(enum_) => {
                        accepted.extend(
                            enum_
                                .variants()
                                .iter()
                                .map(|v| variant_accepted(&path, &v.name, v.has_fields)),
                        );
                    }
                    None => accepted.push(Accepted::Type(ty)),
                },
                _ => {}
            }
        }
        Some(_) => {
            if let Some((value, _)) = analyze_literal(world, hint) {
                accepted.push(Accepted::Value(value));
            }
        }
        None => {}
    }
}

/// A variant of the enum at `path`: called as a constructor if it has fields.
fn variant_accepted(path: &str, name: &str, fields: bool) -> Accepted {
    let path = eco_format!("{path}.{name}");
    if fields { Accepted::Constructor(path) } else { Accepted::Variant(path) }
}

/// The value of a literal, without tracing.
fn analyze_literal(
    world: &dyn IdeWorld,
    node: &LinkedNode,
) -> Option<(Value, Option<Styles>)> {
    let literal = matches!(
        node.cast::<ast::Expr>()?,
        ast::Expr::None(_)
            | ast::Expr::Auto(_)
            | ast::Expr::Bool(_)
            | ast::Expr::Int(_)
            | ast::Expr::Float(_)
            | ast::Expr::Numeric(_)
            | ast::Expr::Str(_)
    );
    if !literal {
        return None;
    }
    analyze_expr(world, node).into_iter().next()
}

/// The types a built-in parameter accepts, like `length | auto`.
fn cast_text(info: &CastInfo) -> EcoString {
    let mut parts: Vec<EcoString> = vec![];
    info.walk(|info| {
        let part = match info {
            CastInfo::Any => "any".into(),
            CastInfo::Value(value, _) => value.repr(),
            CastInfo::Type(ty) => ty.short_name().into(),
            CastInfo::Union(_) => return,
        };
        if !parts.contains(&part) {
            parts.push(part);
        }
    });
    parts.join(" | ").into()
}

/// The text of an expression as written.
fn text(expr: ast::Expr) -> EcoString {
    expr.to_untyped().full_text()
}

/// A completion detail from a type or signature and documentation.
fn join_detail(label: Option<EcoString>, docs: Option<&Docs>) -> Option<EcoString> {
    let summary = docs.map(Docs::summary).filter(|summary| !summary.is_empty());
    match (label, summary) {
        (Some(label), Some(summary)) => Some(ecow::eco_format!("{label}\n\n{summary}")),
        (label, summary) => label.or(summary),
    }
}
