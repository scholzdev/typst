#[doc(inline)]
pub use typst_macros::func;
use typst_syntax::ast::AstNode;

use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};

use comemo::{Tracked, TrackedMut};
use ecow::{EcoString, eco_format};

use typst_syntax::{Edition, Span, Spanned, SyntaxNode, ast};
use typst_utils::{DefSite, LazyHash, Static, singleton};

use crate::diag::{
    At, HintedStrResult, SourceResult, StrResult, Trace, Tracepoint, bail,
};
use crate::engine::Engine;
use crate::foundations::{
    Args, BindingAccess, BindingGuard, Bytes, CastInfo, Content, Context, CustomType,
    Element, FromValue, IntoArgs, LocatableSelector, Pattern, PluginFunc, Repr, Scope,
    Selector, Since, Type, Value, cast, scope, ty,
};

/// A mapping from argument values to a return value.
///
/// You can call a function by writing a comma-separated list of function
/// _arguments_ enclosed in parentheses directly after the function name.
/// Additionally, you can pass any number of trailing content block arguments to
/// a function _after_ the normal argument list. If the normal argument list
/// would become empty, it can be omitted. Typst supports positional and named
/// arguments. The former are identified by position and type, while the latter
/// are written as `name: value`.
///
/// Within math mode, function calls have special behaviour. See the
/// @math[math documentation] for more details.
///
/// = Example <example>
/// ```example
/// // Call a function.
/// #list([A], [B])
///
/// // Named arguments and trailing
/// // content blocks.
/// #enum(start: 2)[A][B]
///
/// // Version without parentheses.
/// #list[A][B]
/// ```
///
/// Functions are a fundamental building block of Typst. Typst provides
/// functions for a variety of typesetting tasks. Moreover, the markup you write
/// is backed by functions and all styling happens through functions. This
/// reference lists all available functions and how you can use them. Please
/// also refer to the documentation about @reference:styling:set-rules[set] and
/// @reference:styling:show-rules[show] rules to learn about additional ways you
/// can work with functions in Typst.
///
/// = Element functions <element-functions>
/// Some functions are associated with _elements_ like @heading[headings] or
/// @table[tables]. When called, these create an element of their respective
/// kind. In contrast to normal functions, they can further be used in
/// @reference:styling:set-rules[set rules],
/// @reference:styling:show-rules[show rules], and @selector[selectors].
///
/// = Function scopes <function-scopes>
/// Functions can hold related definitions in their own scope, similar to a
/// @reference:scripting:modules[module]. Examples of this are @assert.eq or
/// @list.item. However, this feature is currently only available for built-in
/// functions.
///
/// = Defining functions <defining-functions>
/// You can define your own function with a
/// @reference:scripting:bindings[let binding] that has a parameter list after
/// the binding's name. The parameter list can contain mandatory positional
/// parameters like `x`, named parameters with default values like `x = 1` and
/// @arguments[argument sinks] like `..rest`. A call passes a named argument
/// with a colon, as in `f(x: 2)`. Each parameter can also declare its type
/// after a colon. See @reference:scripting:type-hints[type hints] and, for
/// files written in upstream Typst's syntax,
/// @reference:scripting:editions[editions].
///
/// A parameter with a type is named: `name: str` must be passed as
/// `greet(name: "Ada")`, while `age: int?` can be left out and is `{none}`
/// then, and `n: int = 1` has the default `{1}`. A `_` before the name makes a
/// typed parameter positional, as in `_ name: str`. A call can pass a
/// positional parameter by position or by name. A positional parameter whose
/// type is optional, like `_ age: int?`, can be left out. Such optional
/// parameters must come after the required positional ones, because the
/// positional arguments go to the positional parameters that are not passed by
/// name, in order.
///
/// ```example
/// #let greet(_ name: str, age: int?, title: str = "") = {
///   [#title #name]
///   if age != none [ (#age)]
/// }
///
/// #greet("Ada") \
/// #greet("Ada", age: 36) \
/// #greet(name: "Alan", title: "Dr.")
/// ```
///
/// The right-hand side of a function binding is the function body, which can be
/// a block or any other expression. It defines the function's return value and
/// can depend on the parameters. If the function body is a
/// @reference:scripting:blocks[code block], the return value is the result of
/// joining the values of each expression in the block.
///
/// Within a function body, the `return` keyword can be used to exit early and
/// optionally specify a return value. If no explicit return value is given, the
/// body evaluates to the result of joining all expressions preceding the
/// `return`.
///
/// Functions that don't return any meaningful value return @none instead. The
/// return type of such functions is not explicitly specified in the
/// documentation. (An example of this is @array.push).
///
/// ```example
/// #let alert(body, fill = red) = {
///   set text(white)
///   set align(center)
///   rect(
///     fill: fill,
///     inset: 8pt,
///     radius: 4pt,
///     [*Warning:\ #body*],
///   )
/// }
///
/// #alert[
///   Danger is imminent!
/// ]
///
/// #alert(fill: blue)[
///   KEEP OFF TRACKS
/// ]
/// ```
///
/// = Return types <return-types>
/// A function defined with `{let}` can declare which values it returns by
/// writing `->` and a @reference:scripting:type-hints[type pattern] after its
/// parameters. Like the type hints of parameters, the type pattern is evaluated
/// once, when the function is defined.
///
/// Each time the function returns, its result is converted the way an argument
/// of a parameter with the same type hint would be. A result that doesn't match
/// is an error at the returned expression, or at the function body if the
/// body's value is the result. This includes an explicit `{return}` and the
/// `{none}` that a body without a value results in.
///
/// ```example
/// #let scaled(_ size: length, _ factor: float) -> length = size * factor
/// #let initial(_ name: str) -> str? = {
///   if name == "" { return none }
///   name.first()
/// }
///
/// #scaled(2pt, 3) \
/// #initial("Typst")
/// ```
///
/// Only functions defined with `{let}` can declare a return type. Writing `->`
/// after the parameters of an @function:unnamed[unnamed function] is an error.
///
/// A parameter, binding, or result can also require a function of a certain
/// shape with a @reference:scripting:type-hints[function type] like
/// `{int -> bool}`: `{let compose(_ f: int -> int, _ g: int -> int) -> int -> int}`.
///
/// = Functions that call each other <mutual-recursion>
/// A function can call itself, and function definitions that directly follow
/// each other can also call each other, regardless of their order. Only
/// whitespace and comments may separate them. Any other statement in between
/// ends the group, and a function can then only call the functions defined
/// above it.
///
/// Within a group, a function only reaches a later one if the name meant
/// nothing where the function was defined. If a variable or a function of the
/// same name already existed, the function keeps using that one, just like it
/// would without the group. Default values of parameters are still evaluated
/// where the function is defined, so they cannot use later functions.
///
/// ```example
/// #let is-even(n) = if n == 0 { true } else { is-odd(n - 1) }
/// #let is-odd(n) = if n == 0 { false } else { is-even(n - 1) }
///
/// 10 is #if is-even(10) [even] else [odd].
/// ```
///
/// = Importing functions <importing-functions>
/// Functions can be imported from one file
/// (@reference:scripting:modules[`module`]) into another using `{import}`. For
/// example, assume that we have defined the `alert` function from the previous
/// example in a file called `foo.typ`. We can import it into another file by
/// writing `{import "foo.typ": alert}`.
///
/// = #short-or-long[Unnamed][Unnamed functions] <unnamed>
/// You can also create an unnamed function without creating a binding by
/// specifying a parameter list followed by `=>` and the function body. If your
/// function has just one parameter, the parentheses around the parameter list
/// are optional. Unnamed functions are mainly useful for show rules, but also
/// as arguments to other functions, like @array.position.
///
/// ```example
/// #show "once?": it => [#it #it]
/// once?
/// ```
///
/// = Note on function purity <note-on-function-purity>
/// In Typst, all functions are _pure._ This means that for the same arguments,
/// they always return the same result. They cannot "remember" things to produce
/// another value when they are called a second time.
///
/// The only exception are built-in methods like
/// @array.push[`array.push(value)`]. These can modify the values they are
/// called on.
#[ty(scope, cast, name = "function", since = "forever")]
#[derive(Clone, Hash)]
pub struct Func {
    /// The internal representation.
    inner: FuncInner,
    /// The span with which errors are reported when this function is called.
    span: Span,
}

/// The different kinds of function representations.
#[derive(Clone, PartialEq, Hash)]
enum FuncInner {
    /// A native Rust function.
    Native(Static<NativeFuncData>),
    /// A function for an element.
    Element(Element),
    /// A user-defined closure.
    Closure(Arc<LazyHash<Closure>>),
    /// A plugin WebAssembly function.
    Plugin(Arc<PluginFunc>),
    /// A nested function with pre-applied arguments.
    With(Arc<With>),
    /// The constructor of a custom type.
    Custom(CustomType),
}

impl FuncInner {
    /// The span of the function parameters.
    pub fn params_span(&self) -> Span {
        match self {
            Self::Native(_) => Span::detached(),
            Self::Element(_) => Span::detached(),
            Self::Closure(closure) => closure.params_span,
            Self::Plugin(_) => Span::detached(),
            Self::With(with) => with.params_span,
            Self::Custom(_) => Span::detached(),
        }
    }
}

/// A function with pre-applied arguments.
#[derive(Clone, PartialEq, Hash)]
struct With {
    /// The function that will be called.
    func: Func,
    /// The pre-applied arguments.
    args: Args,
    /// The parameters span of the inner function; it will only be
    /// non-detached when the inner node is a closure.
    ///
    /// Store this here to avoid potentially costly recursion when reading the
    /// span, because it's accessed on every function call.
    params_span: Span,
}

impl Func {
    /// The function's name (e.g. `min`).
    ///
    /// Returns `None` if this is an anonymous closure.
    pub fn name(&self) -> Option<&str> {
        match &self.inner {
            FuncInner::Native(native) => Some(native.name),
            FuncInner::Element(elem) => Some(elem.name()),
            FuncInner::Closure(closure) => closure.name(),
            FuncInner::Plugin(func) => Some(func.name()),
            FuncInner::With(with) => with.func.name(),
            FuncInner::Custom(ty) => Some(ty.name()),
        }
    }

    /// The user-defined closure this function is, if it is one.
    pub fn as_closure(&self) -> Option<&Closure> {
        match &self.inner {
            FuncInner::Closure(closure) => Some(closure),
            _ => None,
        }
    }

    /// The function's title case name, for use in documentation (e.g. `Minimum`).
    ///
    /// Returns `None` if this is a closure.
    pub fn title(&self) -> Option<&'static str> {
        match &self.inner {
            FuncInner::Native(native) => Some(native.title),
            FuncInner::Element(elem) => Some(elem.title()),
            FuncInner::Closure(_) => None,
            FuncInner::Plugin(_) => None,
            FuncInner::With(with) => with.func.title(),
            FuncInner::Custom(_) => None,
        }
    }

    /// The version of Typst the function was introduced in.
    pub fn since(&self) -> Option<Since> {
        match &self.inner {
            FuncInner::Native(native) => native.since,
            FuncInner::Element(elem) => elem.since(),
            FuncInner::Closure(_) => None,
            FuncInner::Plugin(_) => None,
            FuncInner::With(with) => with.func.since(),
            FuncInner::Custom(_) => None,
        }
    }

    /// Documentation for the function (as Markdown).
    pub fn docs(&self) -> Option<&'static str> {
        match &self.inner {
            FuncInner::Native(native) => Some(native.docs),
            FuncInner::Element(elem) => Some(elem.docs()),
            FuncInner::Closure(_) => None,
            FuncInner::Plugin(_) => None,
            FuncInner::With(with) => with.func.docs(),
            FuncInner::Custom(_) => None,
        }
    }

    /// Whether the function is known to be contextual.
    pub fn contextual(&self) -> Option<bool> {
        match &self.inner {
            FuncInner::Native(native) => Some(native.contextual),
            _ => None,
        }
    }

    /// Get details about this function's parameters if available.
    pub fn params(&self) -> Box<dyn Iterator<Item = ParamInfo> + '_> {
        match &self.inner {
            FuncInner::Native(native) => {
                Box::new(native.0.params.iter().map(ParamInfo::Native))
            }
            FuncInner::Element(elem) => {
                Box::new(elem.params().iter().map(ParamInfo::Native))
            }
            FuncInner::Closure(closure) => {
                Box::new(closure.params().map(ParamInfo::Closure))
            }
            FuncInner::Plugin(_) => Box::new([ParamInfo::Plugin].into_iter()),
            // TODO: We could take into account the known arguments.
            FuncInner::With(with) => with.func.params(),
            FuncInner::Custom(ty) => Box::new(ty.params()),
        }
    }

    /// Get the parameter info for a parameter with the given name if it exist.
    pub fn param(&self, name: &str) -> Option<ParamInfo> {
        self.params().find(|param| param.name() == Some(name))
    }

    /// Get details about the function's return type.
    pub fn returns(&self) -> Option<&'static CastInfo> {
        match &self.inner {
            FuncInner::Native(native) => Some(&native.0.returns),
            FuncInner::Element(_) | FuncInner::Custom(_) => {
                Some(singleton!(CastInfo, CastInfo::Type(Type::of::<Content>())))
            }
            FuncInner::Closure(_) => None,
            FuncInner::Plugin(_) => None,
            FuncInner::With(with) => with.func.returns(),
        }
    }

    /// What the function returns, as far as its definition tells. That is the
    /// declared return type of a closure and the return type of a native
    /// function, unless it returns any value.
    pub fn return_pattern(&self) -> Option<Pattern> {
        match &self.inner {
            FuncInner::Closure(closure) => closure.returns.clone(),
            FuncInner::Custom(ty) => Some(Pattern::Type(ty.instance_type())),
            FuncInner::With(with) => with.func.return_pattern(),
            _ => Pattern::from_cast_info(self.returns()?),
        }
    }

    /// How many positional arguments `.with` applied to the function.
    pub fn applied_positional(&self) -> usize {
        match &self.inner {
            FuncInner::With(with) => {
                let applied = with.args.items.iter().filter(|arg| arg.name.is_none());
                applied.count() + with.func.applied_positional()
            }
            _ => 0,
        }
    }

    /// Whether `.with` applied a named argument with the given name to the
    /// function.
    pub fn applies_named(&self, name: &str) -> bool {
        match &self.inner {
            FuncInner::With(with) => {
                with.args.items.iter().any(|arg| arg.name.as_deref() == Some(name))
                    || with.func.applies_named(name)
            }
            _ => false,
        }
    }

    /// Search keywords for the function.
    pub fn keywords(&self) -> &'static [&'static str] {
        match &self.inner {
            FuncInner::Native(native) => native.keywords,
            FuncInner::Element(elem) => elem.keywords(),
            FuncInner::Closure(_) => &[],
            FuncInner::Plugin(_) => &[],
            FuncInner::With(with) => with.func.keywords(),
            FuncInner::Custom(_) => &[],
        }
    }

    /// Where the function is defined in the Rust source code (only `Some(_)` if
    /// it is native, and even then it can be `None` if the function is
    /// generated, like the typed HTML API).
    pub fn def_site(&self) -> Option<DefSite> {
        match &self.inner {
            FuncInner::Native(native) => native.def_site,
            FuncInner::Element(elem) => Some(elem.def_site()),
            _ => None,
        }
    }

    /// The function's associated scope of sub-definition.
    pub fn scope(&self) -> Option<&'static Scope> {
        match &self.inner {
            FuncInner::Native(native) => Some(&native.0.scope),
            FuncInner::Element(elem) => Some(elem.scope()),
            FuncInner::Closure(_) => None,
            FuncInner::Plugin(_) => None,
            FuncInner::With(with) => with.func.scope(),
            FuncInner::Custom(_) => None,
        }
    }

    /// Get a field from this function's scope, if possible.
    pub fn field(
        &self,
        field: &str,
        guard: impl BindingGuard,
    ) -> HintedStrResult<&'static Value> {
        let scope =
            self.scope().ok_or("cannot access fields on user-defined functions")?;
        match scope.get(field) {
            Some(binding) => {
                binding.read(guard).or_cannot(format_args!("access field `{field}`"))
            }
            None => match self.name() {
                Some(name) => bail!("function `{name}` does not contain field `{field}`"),
                None => bail!("function does not contain field `{field}`"),
            },
        }
    }

    /// Extract the element function, if it is one.
    pub fn to_element(&self) -> Option<Element> {
        match self.inner {
            FuncInner::Element(func) => Some(func),
            _ => None,
        }
    }

    /// Extract the custom type, if this is the constructor of one.
    pub fn to_custom(&self) -> Option<&CustomType> {
        match &self.inner {
            FuncInner::Custom(ty) => Some(ty),
            _ => None,
        }
    }

    /// Extract the native function data, if this is a native function.
    pub fn to_native(&self) -> Option<&'static NativeFuncData> {
        match self.inner {
            FuncInner::Native(func) => Some(func.0),
            _ => None,
        }
    }

    /// Extract the plugin function, if it is one.
    pub fn to_plugin(&self) -> Option<&PluginFunc> {
        match &self.inner {
            FuncInner::Plugin(func) => Some(func),
            _ => None,
        }
    }

    /// Call the function with the given context and arguments. Then cast the
    /// returned value.
    pub fn call<T: FromValue>(
        &self,
        engine: &mut Engine,
        context: Tracked<Context>,
        args: impl IntoArgs,
        span: Span,
    ) -> SourceResult<T> {
        let point = || Tracepoint::Call(self.name().map(Into::into));
        self.call_traced(engine, context, args, point, span)?.cast().at(span)
    }

    /// Call the function with the given context and arguments, adding a
    /// specific tracepoint.
    pub fn call_traced(
        &self,
        engine: &mut Engine,
        context: Tracked<Context>,
        args: impl IntoArgs,
        make_point: impl Fn() -> Tracepoint,
        span: Span,
    ) -> SourceResult<Value> {
        self.call_impl(engine, context, args.into_args(self.params_span()))
            .trace(engine.world, make_point, span)
    }

    /// Non-generic implementation of `call`.
    #[typst_macros::time(name = "func call", span = self.span())]
    fn call_impl(
        &self,
        engine: &mut Engine,
        context: Tracked<Context>,
        mut args: Args,
    ) -> SourceResult<Value> {
        match &self.inner {
            FuncInner::Native(native) => {
                let value = (native.function.0)(engine, context, &mut args)?;
                args.finish()?;
                Ok(value)
            }
            FuncInner::Element(func) => {
                let value = func.construct(engine, &mut args)?;
                args.finish()?;
                Ok(Value::Content(value))
            }
            FuncInner::Closure(closure) => (engine.library.routines.eval_closure)(
                self,
                closure,
                engine.world,
                engine.library,
                engine.introspector.into_raw(),
                engine.traced,
                TrackedMut::reborrow_mut(&mut engine.sink),
                engine.route.track(),
                context,
                args,
            ),
            FuncInner::Plugin(func) => {
                let inputs = args.all::<Bytes>()?;
                let output = func.call(inputs).at(args.span)?;
                args.finish()?;
                Ok(Value::Bytes(output))
            }
            FuncInner::With(with) => {
                args.items = with.args.items.iter().cloned().chain(args.items).collect();
                with.func.call_impl(engine, context, args)
            }
            FuncInner::Custom(ty) => {
                let value = ty.construct(&mut args, context.styles().ok())?;
                args.finish()?;
                Ok(Value::Content(value))
            }
        }
    }

    /// The span of the function.
    pub fn span(&self) -> Span {
        self.span
    }

    /// The span of the function parameters, falling back to the general report
    /// span, if not available.
    pub fn params_span(&self) -> Span {
        self.inner.params_span().or(self.span)
    }

    /// Attach a span to this function if it doesn't already have one.
    ///
    /// This is used to report errors of the return value of the closure, or
    /// when the closure is used as a value.
    pub fn spanned(mut self, span: Span) -> Self {
        if self.span.is_detached() {
            self.span = span;
        }
        self
    }
}

#[scope]
impl Func {
    /// Returns a new function that has the given arguments pre-applied.
    #[func(since = "forever")]
    pub fn with(
        self,
        args: &mut Args,
        /// The arguments to apply to the function.
        #[external]
        #[variadic]
        arguments: Vec<Value>,
    ) -> Func {
        Self {
            span: self.span,
            inner: FuncInner::With(Arc::new(With {
                params_span: self.inner.params_span(),
                func: self,
                args: args.take(),
            })),
        }
    }

    /// Returns a selector that filters for elements belonging to this function
    /// whose fields have the values of the given arguments.
    ///
    /// ```example
    /// #show heading.where(level: 2): set text(blue)
    /// = Section
    /// == Subsection
    /// === Sub-subsection
    /// ```
    #[func(since = "forever")]
    pub fn where_(
        self,
        args: &mut Args,
        /// The fields to filter for.
        #[variadic]
        #[external]
        fields: Vec<Value>,
    ) -> StrResult<Selector> {
        let fields = args.to_named();
        args.items.retain(|arg| arg.name.is_none());

        if let Some(ty) = self.to_custom() {
            return ty.select_where(fields);
        }

        let element = self
            .to_element()
            .ok_or("`where()` can only be called on element functions")?;

        let fields = fields
            .into_iter()
            .map(|(key, value)| {
                element.field_id(&key).map(|id| (id, value)).ok_or_else(|| {
                    eco_format!(
                        "element `{}` does not have field `{}`",
                        element.name(),
                        key
                    )
                })
            })
            .collect::<StrResult<smallvec::SmallVec<_>>>()?;

        Ok(element.where_(fields))
    }

    /// Returns a selector that filters for elements belonging to this function
    /// that are contained within an element matching the `ancestor` selector.
    ///
    /// This is a shorthand for
    /// `{selector(func).within(ancestor)}`. See @selector.within for details.
    ///
    /// ```example
    /// #show raw.within(figure): set text(red)
    ///
    /// Inline `raw` text.
    /// #figure(
    ///   `raw` + [ in a figure],
    ///   caption: [The caption],
    /// )
    /// ```
    #[func(since = "unreleased")]
    pub fn within(
        self,
        /// Only elements that are descendants of an element matching this
        /// selector are selected.
        ancestor: LocatableSelector,
    ) -> StrResult<Selector> {
        let element = self
            .to_element()
            .ok_or("`within()` can only be called on element functions")?;
        Ok(Selector::Elem(element, None).within(ancestor))
    }
}

impl Debug for Func {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "Func({})", self.name().unwrap_or(".."))
    }
}

impl Repr for Func {
    fn repr(&self) -> EcoString {
        const DEFAULT: &str = "(..) => ..";
        match &self.inner {
            FuncInner::Native(native) => native.name.into(),
            FuncInner::Element(elem) => elem.name().into(),
            FuncInner::Closure(closure) => closure.name().unwrap_or(DEFAULT).into(),
            FuncInner::Plugin(func) => func.name().clone(),
            FuncInner::With(_) => DEFAULT.into(),
            FuncInner::Custom(ty) => ty.name().into(),
        }
    }
}

impl PartialEq for Func {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl PartialEq<&'static NativeFuncData> for Func {
    fn eq(&self, other: &&'static NativeFuncData) -> bool {
        match &self.inner {
            FuncInner::Native(native) => *native == Static(*other),
            _ => false,
        }
    }
}

impl PartialEq<Element> for Func {
    fn eq(&self, other: &Element) -> bool {
        match &self.inner {
            FuncInner::Element(elem) => elem == other,
            _ => false,
        }
    }
}

impl From<FuncInner> for Func {
    fn from(inner: FuncInner) -> Self {
        Self { inner, span: Span::detached() }
    }
}

impl From<&'static NativeFuncData> for Func {
    fn from(data: &'static NativeFuncData) -> Self {
        FuncInner::Native(Static(data)).into()
    }
}

impl From<Element> for Func {
    fn from(func: Element) -> Self {
        FuncInner::Element(func).into()
    }
}

impl From<Closure> for Func {
    fn from(closure: Closure) -> Self {
        FuncInner::Closure(Arc::new(LazyHash::new(closure))).into()
    }
}

impl From<CustomType> for Func {
    fn from(ty: CustomType) -> Self {
        FuncInner::Custom(ty).into()
    }
}

impl From<PluginFunc> for Func {
    fn from(func: PluginFunc) -> Self {
        FuncInner::Plugin(Arc::new(func)).into()
    }
}

/// Details about a function parameter.
#[derive(Debug, Clone)]
pub enum ParamInfo {
    /// Details about a parameter of a native, Rust-defined function.
    Native(&'static NativeParamInfo),
    /// Details about a user-defined function.
    Closure(Spanned<ClosureParamInfo>),
    /// A plugin's sole variadic bytes parameter.
    Plugin,
}

impl ParamInfo {
    /// Attempts to cast to a native parameter info.
    pub fn to_native(&self) -> Option<&'static NativeParamInfo> {
        match self {
            Self::Native(native) => Some(native),
            _ => None,
        }
    }

    /// The parameter's name, if any.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Native(info) => Some(info.name),
            Self::Closure(info) => match &info.v {
                ClosureParamInfo::Pos { name, .. } => name.as_deref(),
                ClosureParamInfo::Sink { name, .. } => name.as_deref(),
                ClosureParamInfo::Named { name, .. }
                | ClosureParamInfo::NamedRequired { name, .. } => Some(name),
            },
            Self::Plugin => None,
        }
    }

    /// The parameter's default value, if any.
    pub fn default(&self) -> Option<Value> {
        match self {
            Self::Native(info) => info.default.map(|f| f()),
            Self::Closure(info) => match &info.v {
                ClosureParamInfo::Named { default, .. } => Some(default.clone()),
                _ => None,
            },
            Self::Plugin => None,
        }
    }

    /// Whether the parameter is positional (includes variadic).
    pub fn positional(&self) -> bool {
        match self {
            Self::Native(info) => info.positional,
            Self::Closure(info) => matches!(
                &info.v,
                ClosureParamInfo::Pos { .. } | ClosureParamInfo::Sink { .. }
            ),
            Self::Plugin => true,
        }
    }

    /// Whether the parameter is named.
    pub fn named(&self) -> bool {
        match self {
            Self::Native(info) => info.named,
            Self::Closure(info) => matches!(
                &info.v,
                ClosureParamInfo::Named { .. }
                    | ClosureParamInfo::NamedRequired { .. }
                    | ClosureParamInfo::Pos { name: Some(_), by_name: true, .. }
            ),
            Self::Plugin => false,
        }
    }

    /// Whether the parameter is variadic.
    pub fn variadic(&self) -> bool {
        match self {
            Self::Native(info) => info.variadic,
            Self::Closure(info) => matches!(&info.v, ClosureParamInfo::Sink { .. }),
            Self::Plugin => true,
        }
    }

    /// Whether the parameter is required.
    pub fn required(&self) -> bool {
        match self {
            Self::Native(info) => info.required,
            Self::Closure(info) => {
                matches!(
                    &info.v,
                    ClosureParamInfo::Pos { optional: false, .. }
                        | ClosureParamInfo::NamedRequired { .. }
                )
            }
            Self::Plugin => false,
        }
    }

    /// Whether the parameter is settable.
    pub fn settable(&self) -> bool {
        match self {
            Self::Native(info) => info.settable,
            Self::Closure(_) => false,
            Self::Plugin => false,
        }
    }
}

/// A Typst function that is defined by a native Rust type that shadows a
/// native Rust function.
pub trait NativeFunc {
    /// Get the function for the native Rust type.
    fn func() -> Func {
        Func::from(Self::data())
    }

    /// Get the function data for the native Rust function.
    fn data() -> &'static NativeFuncData;
}

/// Defines a native function.
#[derive(Debug)]
pub struct NativeFuncData {
    /// The implementation of the function.
    pub function: NativeFuncPtr,
    /// The function's normal name (e.g. `align`), as exposed to Typst.
    pub name: &'static str,
    /// The function's title case name (e.g. `Align`).
    pub title: &'static str,
    /// The version of Typst the function was introduced in.
    pub since: Option<Since>,
    /// The documentation for this function as a string.
    pub docs: &'static str,
    /// Where the function is defined in the source code.
    pub def_site: Option<DefSite>,
    /// A list of alternate search terms for this function.
    pub keywords: &'static [&'static str],
    /// Whether this function makes use of context.
    pub contextual: bool,
    /// Definitions in the scope of the function.
    pub scope: DynLazyLock<Scope>,
    /// A list of parameter information for each parameter.
    pub params: DynLazyLock<Vec<NativeParamInfo>>,
    /// Information about the return value of this function.
    pub returns: DynLazyLock<CastInfo>,
}

cast! {
    &'static NativeFuncData,
    self => Func::from(self).into_value(),
}

/// A pointer to a native function's implementation.
pub struct NativeFuncPtr(pub &'static NativeFuncSignature);

/// The signature of a native function's implementation.
type NativeFuncSignature =
    dyn Fn(&mut Engine, Tracked<Context>, &mut Args) -> SourceResult<Value> + Send + Sync;

impl Debug for NativeFuncPtr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad("NativeFuncPtr(..)")
    }
}

/// A `LazyLock` that uses a static closure for initialization instead of only
/// working with function pointers.
///
/// Can be created from a normal function or closure by prepending with a `&`,
/// e.g. `LazyLock::new(&|| "hello")`. Can be created from a dynamic closure
/// by allocating and then leaking it. This is equivalent to having it
/// statically allocated, but allows for it to be generated at runtime.
type DynLazyLock<T> = LazyLock<T, &'static (dyn Fn() -> T + Send + Sync)>;

/// Describes a function parameter.
#[derive(Debug, Clone)]
pub struct NativeParamInfo {
    /// The parameter's name.
    pub name: &'static str,
    /// Documentation for the parameter.
    pub docs: &'static str,
    /// Where the parameter is defined in the source code.
    pub def_site: Option<DefSite>,
    /// Describe what values this parameter accepts.
    pub input: CastInfo,
    /// Creates an instance of the parameter's default value.
    pub default: Option<fn() -> Value>,
    /// Is the parameter positional?
    pub positional: bool,
    /// Is the parameter named?
    ///
    /// Can be true even if `positional` is true if the parameter can be given
    /// in both variants.
    pub named: bool,
    /// Can the parameter be given any number of times?
    pub variadic: bool,
    /// Is the parameter required?
    pub required: bool,
    /// Is the parameter settable with a set rule?
    pub settable: bool,
}

/// Distinguishes between variants of closures.
#[derive(Debug, Clone, Hash)]
pub enum ClosureNode {
    /// A regular closure. Must always be castable to a `ast::Closure`.
    Closure(SyntaxNode),
    /// Synthetic closure used for `context` expressions. Can be any `ast::Expr`
    /// and has no parameters.
    Context(SyntaxNode),
    /// Synthetic closure for a field accessor like `.name`. Must always be
    /// castable to an `ast::Accessor` and has a single positional parameter.
    Accessor(SyntaxNode),
}

/// A user-defined closure.
#[derive(Debug, Clone)]
pub struct Closure {
    /// The closure's syntax node.
    pub node: ClosureNode,
    /// Default values of named parameters, already cast through their type
    /// hints.
    pub defaults: Vec<Value>,
    /// The type hints of the parameters, in parameter order. Parameters past
    /// the end have no hint, so this is empty if none has one.
    pub hints: Vec<Option<Pattern>>,
    /// The declared return type, which the returned value is cast through.
    pub returns: Option<Pattern>,
    /// Captured values from outer scopes.
    pub captured: Scope,
    /// The number of positional parameters in the closure.
    pub num_pos_params: usize,
    /// The edition of the code that defines the closure. In the fork's
    /// edition, positional parameters can also be passed by name.
    pub edition: Edition,
    /// The span of the function parameters.
    pub params_span: Span,
    /// The group of function definitions this closure calls into, with its
    /// own index in the group.
    pub group: Option<(ClosureGroup, usize)>,
}

impl Hash for Closure {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // A grouped closure is fully determined by its group and index, and
        // hashing only those keeps rebuilding it on each call cheap.
        self.group.hash(state);
        if self.group.is_some() {
            return;
        }
        let Self {
            node,
            defaults,
            hints,
            returns,
            captured,
            num_pos_params,
            edition,
            params_span,
            group: _,
        } = self;
        node.hash(state);
        defaults.hash(state);
        hints.hash(state);
        returns.hash(state);
        captured.hash(state);
        num_pos_params.hash(state);
        edition.hash(state);
        params_span.hash(state);
    }
}

impl Closure {
    /// The name of the closure.
    pub fn name(&self) -> Option<&str> {
        match self.node {
            ClosureNode::Closure(ref node) => {
                node.cast::<ast::Closure>()?.name().map(|ident| ident.as_str())
            }
            ClosureNode::Context(_) | ClosureNode::Accessor(_) => None,
        }
    }

    /// Returns details about this closure's parameters.
    pub fn params(&self) -> impl Iterator<Item = Spanned<ClosureParamInfo>> {
        let params = match self.node {
            ClosureNode::Closure(ref node) => Some(
                node.cast::<ast::Closure>()
                    .expect("node to be an `ast::Closure`")
                    .params()
                    .children(),
            ),
            ClosureNode::Context(_) | ClosureNode::Accessor(_) => None,
        };
        let accessor = matches!(self.node, ClosureNode::Accessor(_)).then(|| {
            let info = ClosureParamInfo::Pos {
                name: Some("it".into()),
                hint: None,
                by_name: false,
                optional: false,
            };
            Spanned::new(info, self.params_span)
        });

        let mut defaults = self.defaults.iter();
        let mut hints = self.hints.iter();
        let declared = params.into_iter().flatten().map(move |param| {
            let hint = hints.next().cloned().flatten();
            let info = match param {
                ast::Param::Pos(ast::Pattern::Typed(typed)) if typed.named() => {
                    let name = match typed.pattern() {
                        ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
                            ident.get().clone()
                        }
                        _ => unreachable!(),
                    };
                    if typed.optional() {
                        ClosureParamInfo::Named { name, default: Value::None, hint }
                    } else {
                        ClosureParamInfo::NamedRequired { name, hint }
                    }
                }
                ast::Param::Pos(mut pattern) => {
                    let mut optional = false;
                    if let ast::Pattern::Typed(typed) = pattern {
                        pattern = typed.pattern();
                        optional = matches!(typed.hint(), ast::Expr::OptionalType(_));
                    }
                    ClosureParamInfo::Pos {
                        name: match pattern {
                            ast::Pattern::Normal(ast::Expr::Ident(ident)) => {
                                Some(ident.get().clone())
                            }
                            _ => None,
                        },
                        hint,
                        by_name: self.edition == Edition::Fork,
                        optional,
                    }
                }
                ast::Param::Spread(spread) => ClosureParamInfo::Sink {
                    name: spread.sink_ident().map(|ident| ident.get().clone()),
                    hint,
                },
                ast::Param::Named(named) => ClosureParamInfo::Named {
                    name: named.name().get().clone(),
                    default: defaults.next().unwrap().clone(),
                    hint,
                },
            };
            Spanned::new(info, param.span())
        });
        declared.chain(accessor)
    }
}

cast! {
    Closure,
    self => Value::Func(self.into()),
}

/// Function definitions that directly follow each other in a block and may
/// call each other regardless of their order.
///
/// Members are stored as they were defined, without the group. A member that
/// calls other members is rebuilt with the group whenever it is looked up, so
/// members never contain each other and hashing them terminates.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct ClosureGroup(Arc<LazyHash<Vec<GroupMember>>>);

/// A member of a [`ClosureGroup`].
#[derive(Debug, PartialEq, Hash)]
struct GroupMember {
    /// The function as defined, without the group.
    func: Func,
    /// The indices of the members this one calls through the group.
    links: Vec<usize>,
}

impl ClosureGroup {
    /// Groups closures, where `links[i]` holds the indices of the members the
    /// `i`-th closure calls through the group.
    pub fn new(funcs: Vec<Func>, links: Vec<Vec<usize>>) -> Self {
        let members = funcs
            .into_iter()
            .zip(links)
            .map(|(func, links)| GroupMember { func, links })
            .collect();
        Self(Arc::new(LazyHash::new(members)))
    }

    /// The function value of the member with the given index.
    pub fn member(&self, index: usize) -> Func {
        let member = &self.0[index];
        match &member.func.inner {
            FuncInner::Closure(closure) if !member.links.is_empty() => {
                let closure = Closure {
                    group: Some((self.clone(), index)),
                    ..Closure::clone(closure)
                };
                Func::from(closure).spanned(member.func.span)
            }
            _ => member.func.clone(),
        }
    }

    /// The members the member with the given index calls, with the names they
    /// were defined under.
    pub fn links(&self, index: usize) -> impl Iterator<Item = (ast::Ident<'_>, Func)> {
        self.0[index].links.iter().filter_map(|&link| {
            let FuncInner::Closure(closure) = &self.0[link].func.inner else {
                return None;
            };
            let ClosureNode::Closure(node) = &closure.node else { return None };
            let name = node.cast::<ast::Closure>()?.name()?;
            Some((name, self.member(link)))
        })
    }
}

/// Details about a closure parameter, including its type hint if it has one.
#[derive(Debug, Clone)]
pub enum ClosureParamInfo {
    /// A positional parameter. It might have a name, but it could also be a
    /// pattern. With a name, it can also be passed by name if `by_name` is
    /// set. It is optional and `none` when left out if it is typed as `T?`.
    Pos { name: Option<EcoString>, hint: Option<Pattern>, by_name: bool, optional: bool },
    /// A sink parameter. Might have a name, but could also just be a discarding
    /// sink.
    Sink { name: Option<EcoString>, hint: Option<Pattern> },
    /// A named parameter with its name and default value.
    Named { name: EcoString, default: Value, hint: Option<Pattern> },
    /// A named parameter without a default, which a call must pass: `x: int`.
    NamedRequired { name: EcoString, hint: Option<Pattern> },
}

impl ClosureParamInfo {
    /// The parameter's declared type, if any.
    pub fn hint(&self) -> Option<&Pattern> {
        match self {
            Self::Pos { hint, .. }
            | Self::Sink { hint, .. }
            | Self::Named { hint, .. }
            | Self::NamedRequired { hint, .. } => hint.as_ref(),
        }
    }
}
