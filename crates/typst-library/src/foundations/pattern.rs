use std::sync::Arc;

use ecow::{EcoString, EcoVec, eco_format};

use crate::diag::{HintedStrResult, bail};
use crate::foundations::{
    Array, AutoValue, CastInfo, Content, CustomElem, Dict, FromValue, Func, IntoValue,
    NativeType, NoneValue, ParamInfo, Regex, Repr, Selector, Str, StyleChain, Symbol,
    Type, Value, ops, repr, ty,
};
use crate::layout::{Length, Rel};

/// A description of values, as written after `is`.
///
/// A pattern is created from the value after `is` in a type hint or test, and
/// by joining alternatives with `|`:
///
/// - A type matches values of that type.
/// - An element function, a matchable selector or a label matches content.
/// - Any other value matches values equal to it.
/// - A function type like `int -> bool` matches functions that fit it.
/// - Alternatives match a value if any of them does.
#[ty]
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum Pattern {
    /// Matches values of this type.
    Type(Type),
    /// Matches content this selector matches.
    Selector(Selector),
    /// Matches values equal to this one.
    Value(Value),
    /// Matches functions that fit this function type.
    Func(Arc<FuncPattern>),
    /// Matches arrays whose elements all match this pattern.
    Array(Arc<Pattern>),
    /// Matches dictionaries whose values all match this pattern.
    Dict(Arc<Pattern>),
    /// Matches values any of these alternatives match. Never nested.
    Union(EcoVec<Pattern>),
}

impl Pattern {
    /// Interprets a value as a pattern.
    ///
    /// Fails for selectors that need the document to decide whether they
    /// match.
    pub fn new(value: Value) -> HintedStrResult<Self> {
        Ok(match value {
            Value::Type(ty) => Self::Type(ty),
            Value::Label(label) => Self::Selector(Selector::Label(label)),
            Value::Func(func) => match func.to_element() {
                Some(elem) => Self::Selector(elem.select()),
                None => Self::Value(Value::Func(func)),
            },
            Value::Dyn(ref dynamic) => {
                if let Some(pattern) = dynamic.downcast::<Self>() {
                    pattern.clone()
                } else if let Some(selector) = dynamic.downcast::<Selector>() {
                    Self::from_selector(selector)?
                } else if dynamic.is::<Regex>() {
                    bail!(
                        "regular expressions cannot be used as patterns";
                        hint: "use a string to match a string literally"
                    );
                } else {
                    Self::Value(value)
                }
            }
            value => Self::Value(value),
        })
    }

    /// Interprets a selector as a pattern, splitting its alternatives so that
    /// error messages can list them.
    fn from_selector(selector: &Selector) -> HintedStrResult<Self> {
        if let Selector::Or(alternatives) = selector {
            let mut union = EcoVec::new();
            for alternative in alternatives {
                union.extend(Self::from_selector(alternative)?.into_alternatives());
            }
            return Ok(Self::Union(union));
        }

        check_matchable(selector)?;
        Ok(Self::Selector(selector.clone()))
    }

    /// A function type with the given parameter and return types.
    pub fn func(params: EcoVec<Self>, returns: Self) -> Self {
        Self::Func(Arc::new(FuncPattern { params, returns }))
    }

    /// Describes what a native function returns or a parameter takes, unless
    /// that is any value.
    pub fn from_cast_info(info: &CastInfo) -> Option<Self> {
        Some(match info {
            CastInfo::Any => return None,
            CastInfo::Value(value, _) => Self::Value(value.clone()),
            CastInfo::Type(ty) => Self::Type(ty.clone()),
            CastInfo::Union(infos) => {
                let mut alternatives = EcoVec::new();
                for info in infos {
                    alternatives.extend(Self::from_cast_info(info)?.into_alternatives());
                }
                Self::Union(alternatives)
            }
        })
    }

    /// Joins two patterns into one that matches values either matches.
    pub fn union(self, other: Self) -> Self {
        let mut alternatives = self.into_alternatives();
        alternatives.extend(other.into_alternatives());
        Self::Union(alternatives)
    }

    /// The alternatives of this pattern, which is just the pattern itself
    /// unless it is a union.
    fn alternatives(&self) -> &[Self] {
        match self {
            Self::Union(alternatives) => alternatives,
            other => std::slice::from_ref(other),
        }
    }

    /// Like [`Self::alternatives`], but owned.
    fn into_alternatives(self) -> EcoVec<Self> {
        match self {
            Self::Union(alternatives) => alternatives,
            other => EcoVec::from([other]),
        }
    }

    /// Whether the value matches the pattern exactly, without any conversion.
    ///
    /// The style chain is used to resolve fields of selectors with `where`.
    pub fn test(&self, value: &Value, styles: Option<StyleChain>) -> bool {
        match self {
            Self::Type(ty) => {
                value.ty() == *ty
                    || matches!(value, Value::Content(content)
                        if *ty == Type::of::<Content>()
                            || content
                                .to_packed::<CustomElem>()
                                .is_some_and(|elem| elem.ty_value() == *ty))
            }
            Self::Selector(selector) => {
                matches!(value, Value::Content(content) if selector.matches(content, styles))
            }
            Self::Value(expected) => ops::equal(value, expected),
            Self::Func(ty) => {
                matches!(value, Value::Func(func) if ty.mismatch(func).is_none())
            }
            Self::Array(elem) => matches!(value, Value::Array(array)
                if array.iter().all(|item| elem.test(item, styles))),
            Self::Dict(elem) => matches!(value, Value::Dict(dict)
                if dict.iter().all(|(_, item)| elem.test(item, styles))),
            Self::Union(alternatives) => {
                alternatives.iter().any(|pattern| pattern.test(value, styles))
            }
        }
    }

    /// Whether every value that matches the other pattern also matches this
    /// one, as far as the patterns tell. With `converting`, a value may also
    /// reach this pattern by the conversion of [`Self::cast`].
    fn covers(&self, other: &Self, converting: bool) -> bool {
        other.alternatives().iter().all(|other| {
            self.alternatives()
                .iter()
                .any(|this| this.covers_single(other, converting))
        })
    }

    /// Like [`Self::covers`], for patterns that are no unions.
    fn covers_single(&self, other: &Self, converting: bool) -> bool {
        let content = Type::of::<Content>();
        match (self, other) {
            (Self::Type(a), Self::Type(b)) => {
                a == b
                    || (*a == content && b.to_custom().is_some())
                    || (converting && converts(a, b))
            }
            (Self::Type(a), Self::Selector(_)) => *a == content,
            (Self::Type(a), Self::Func(_)) => *a == Type::of::<Func>(),
            (Self::Type(a), Self::Array(_)) => *a == Type::of::<Array>(),
            (Self::Type(a), Self::Dict(_)) => *a == Type::of::<Dict>(),
            (Self::Array(a), Self::Array(b)) | (Self::Dict(a), Self::Dict(b)) => {
                a.covers(b, converting)
            }
            (Self::Type(a), Self::Value(value)) => {
                self.test(value, None) || (converting && convert(a, value).is_some())
            }
            (Self::Value(value), Self::Type(ty)) => {
                (*value == Value::None && *ty == Type::of::<NoneValue>())
                    || (*value == Value::Auto && *ty == Type::of::<AutoValue>())
            }
            (Self::Value(a), Self::Value(b)) => ops::equal(a, b),
            (Self::Selector(a), Self::Selector(b)) => a == b,
            (Self::Func(a), Self::Func(b)) => {
                a.params.len() == b.params.len()
                    && a.params.iter().zip(&b.params).all(|(a, b)| b.covers(a, true))
                    && a.returns.covers(&b.returns, false)
            }
            _ => false,
        }
    }

    /// Casts the value as a native parameter described by the pattern would.
    ///
    /// A value the pattern matches is returned unchanged. Otherwise, the first
    /// type alternative that a native parameter would convert the value to
    /// wins, like `{float}` for an integer. The error is the one a native
    /// parameter would report.
    pub fn cast(
        &self,
        value: Value,
        styles: Option<StyleChain>,
    ) -> HintedStrResult<Value> {
        if self.test(&value, styles) {
            return Ok(value);
        }

        for pattern in self.alternatives() {
            if let Self::Type(ty) = pattern
                && let Some(converted) = convert(ty, &value)
            {
                return Ok(converted);
            }
        }

        let mut container_error = None;
        for pattern in self.alternatives() {
            match pattern.cast_elements(&value, styles) {
                Some(Ok(converted)) => return Ok(converted),
                Some(Err(error)) => container_error = Some(error),
                None => {}
            }
        }
        if let (Some(error), false) = (container_error, matches!(self, Self::Union(_))) {
            return Err(error);
        }

        let mut error = self.cast_info().error(&value);
        if let Value::Func(func) = &value {
            for pattern in self.alternatives() {
                if let Self::Func(ty) = pattern
                    && let Some(mismatch) = ty.mismatch(func)
                {
                    error.hint(mismatch);
                }
            }
        }
        Err(error)
    }

    /// Casts the elements of an array or the values of a dictionary, for an
    /// array or dictionary pattern and a matching container. The error names
    /// the first element that does not fit.
    fn cast_elements(
        &self,
        value: &Value,
        styles: Option<StyleChain>,
    ) -> Option<HintedStrResult<Value>> {
        Some(match (self, value) {
            (Self::Array(elem), Value::Array(array)) => (|| {
                let mut out = Array::with_capacity(array.len());
                for (i, item) in array.iter().enumerate() {
                    match elem.cast(item.clone(), styles) {
                        Ok(item) => out.push(item),
                        Err(_) => bail!(
                            "expected {}, found array containing {} at index {i}",
                            self.repr(),
                            item.ty().long_name()
                        ),
                    }
                }
                Ok(Value::Array(out))
            })(),
            (Self::Dict(elem), Value::Dict(dict)) => (|| {
                let mut out = Dict::new();
                for (key, item) in dict {
                    match elem.cast(item.clone(), styles) {
                        Ok(item) => out.insert(key.clone(), item),
                        Err(_) => bail!(
                            "expected {}, found dictionary containing {} at key {}",
                            self.repr(),
                            item.ty().long_name(),
                            key.repr()
                        ),
                    }
                }
                Ok(Value::Dict(out))
            })(),
            _ => return None,
        })
    }

    /// Describes the pattern for error messages and autocompletion.
    pub fn cast_info(&self) -> CastInfo {
        match self {
            Self::Type(ty) => CastInfo::Type(ty.clone()),
            Self::Selector(selector) => {
                CastInfo::Value(selector.clone().into_value(), "")
            }
            Self::Value(value) => CastInfo::Value(value.clone(), ""),
            Self::Func(_) | Self::Array(_) | Self::Dict(_) => {
                CastInfo::Value(Value::dynamic(self.clone()), "")
            }
            Self::Union(alternatives) => {
                CastInfo::Union(alternatives.iter().map(Self::cast_info).collect())
            }
        }
    }
}

impl Repr for Pattern {
    fn repr(&self) -> EcoString {
        match self {
            Self::Type(ty) => ty.repr(),
            Self::Selector(selector) => selector.repr(),
            Self::Value(value) => value.repr(),
            Self::Func(ty) => ty.repr(),
            Self::Array(elem) => eco_format!("array<{}>", elem.repr()),
            Self::Dict(elem) => eco_format!("dictionary<{}>", elem.repr()),
            Self::Union(alternatives) => {
                let pieces: Vec<_> = alternatives
                    .iter()
                    .map(|pattern| pattern.repr_operand(true))
                    .collect();
                pieces.join(" | ").into()
            }
        }
    }
}

impl Pattern {
    /// The representation of the pattern as an operand of `|` or as the only
    /// parameter type of a function type, where function types need
    /// parentheses, and unions do too unless `in_union`.
    fn repr_operand(&self, in_union: bool) -> EcoString {
        match self {
            Self::Func(_) => eco_format!("({})", self.repr()),
            Self::Union(_) if !in_union => eco_format!("({})", self.repr()),
            _ => self.repr(),
        }
    }
}

/// A function type: `(int, str) -> bool`.
///
/// A function fits it if it can take as many positional arguments as the type
/// has parameters, if each typed parameter accepts the values of the
/// corresponding parameter type, and if its declared return type only allows
/// values of the type's return type. Parameters and returns without a type
/// fit anything.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct FuncPattern {
    /// The types of the positional parameters.
    pub params: EcoVec<Pattern>,
    /// The type of the returned values.
    pub returns: Pattern,
}

impl FuncPattern {
    /// Why the function does not fit the type, if it doesn't.
    pub fn mismatch(&self, func: &Func) -> Option<EcoString> {
        let mut fixed = vec![];
        let mut sink = None;
        for param in func.params().filter(ParamInfo::positional) {
            if param.variadic() {
                sink = Some(param);
            } else {
                fixed.push(param);
            }
        }

        // A call through the type passes no named arguments.
        if let Some(name) = func
            .params()
            .filter(|param| param.required() && !param.positional())
            .filter_map(|param| param.name().map(EcoString::from))
            .find(|name| !func.applies_named(name))
        {
            return Some(eco_format!(
                "parameter `{name}` is named, but the type passes positional \
                 arguments; write `_ {name}` to make it positional"
            ));
        }

        let fixed = &fixed[func.applied_positional().min(fixed.len())..];
        let required = fixed.iter().filter(|param| param.required()).count();
        let count = self.params.len();
        if count < required || (sink.is_none() && count > fixed.len()) {
            let takes = match (&sink, required == fixed.len()) {
                (Some(_), _) => eco_format!("at least {required}"),
                (None, true) => eco_format!("{required}"),
                (None, false) => eco_format!("{required} to {}", fixed.len()),
            };
            let noun = if takes == "1" { "argument" } else { "arguments" };
            return Some(eco_format!(
                "the function takes {takes} positional {noun}, \
                 but the type has {count}"
            ));
        }

        for (i, ty) in self.params.iter().enumerate() {
            let Some(param) = fixed.get(i).or(sink.as_ref()) else { continue };
            if let ParamInfo::Closure(info) = param
                && let Some(hint) = info.v.hint()
                && !hint.covers(ty, true)
            {
                let name = match param.name() {
                    Some(name) => eco_format!("`{name}`"),
                    None => eco_format!("{}", i + 1),
                };
                return Some(eco_format!(
                    "parameter {name} takes {}, not {}",
                    hint.repr(),
                    ty.repr(),
                ));
            }
        }

        if let Some(returns) = func.return_pattern()
            && !self.returns.covers(&returns, false)
        {
            return Some(eco_format!(
                "the function returns {}, not {}",
                returns.repr(),
                self.returns.repr(),
            ));
        }

        None
    }
}

impl Repr for FuncPattern {
    fn repr(&self) -> EcoString {
        let params = match self.params.as_slice() {
            [param] => param.repr_operand(false),
            params => {
                let pieces: Vec<_> = params.iter().map(Repr::repr).collect();
                repr::pretty_array_like(&pieces, false).into()
            }
        };
        eco_format!("{params} -> {}", self.returns.repr())
    }
}

/// Fails for selectors that can't decide whether a single piece of content
/// matches.
fn check_matchable(selector: &Selector) -> HintedStrResult<()> {
    match selector {
        Selector::Elem(..)
        | Selector::Label(_)
        | Selector::Location(_)
        | Selector::Can(_) => Ok(()),
        Selector::Or(list) | Selector::And(list) => {
            list.iter().try_for_each(check_matchable)
        }
        Selector::Regex(_) => bail!(
            "text selectors cannot be used as patterns";
            hint: "use a string to match a string literally"
        ),
        Selector::Before { .. } | Selector::After { .. } | Selector::Within { .. } => {
            bail!(
                "this selector cannot be used as a pattern";
                hint: "whether content matches it depends on its place in the document"
            )
        }
    }
}

/// Whether [`convert`] turns values of the type `from` into the type `to`.
fn converts(to: &Type, from: &Type) -> bool {
    let is = |ty: &Type, ty2: Type| *ty == ty2;
    if is(to, Type::of::<f64>()) {
        is(from, Type::of::<i64>())
    } else if is(to, Type::of::<Rel<Length>>()) {
        is(from, Type::of::<Length>()) || is(from, Type::of::<crate::layout::Ratio>())
    } else if is(to, Type::of::<Str>()) {
        is(from, Type::of::<Symbol>())
    } else if is(to, Type::of::<Content>()) {
        is(from, Type::of::<NoneValue>())
            || is(from, Type::of::<Symbol>())
            || is(from, Type::of::<Str>())
    } else {
        false
    }
}

/// Converts a value to the given type the way a native parameter of that type
/// would, for the types whose native parameters accept other types.
///
/// These are the conversions of the `primitive!` casts in `value.rs`.
fn convert(ty: &Type, value: &Value) -> Option<Value> {
    fn via<T: NativeType + FromValue + IntoValue>(value: &Value) -> Option<Value> {
        T::from_value(value.clone()).ok().map(IntoValue::into_value)
    }

    let via = if *ty == Type::of::<f64>() {
        via::<f64>
    } else if *ty == Type::of::<Rel<Length>>() {
        via::<Rel<Length>>
    } else if *ty == Type::of::<Str>() {
        via::<Str>
    } else if *ty == Type::of::<Content>() {
        via::<Content>
    } else if *ty == Type::of::<Func>() {
        via::<Func>
    } else {
        return None;
    };

    via(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundations::{
        Args, Array, AutoValue, Bytes, Datetime, Decimal, Dict, Duration, Label, Module,
        NoneValue, Scope, Styles, Symbol, Version,
    };
    use crate::layout::{Angle, Fr, Ratio};
    use crate::visualize::{Color, Gradient, Tiling};
    use typst_syntax::Span;

    /// A sample value of each kind of value, except for gradients and tilings,
    /// which no native parameter converts from.
    fn samples() -> Vec<Value> {
        vec![
            Value::None,
            Value::Auto,
            Value::Bool(true),
            Value::Int(5),
            Value::Float(1.5),
            Value::Length(Length::zero()),
            Value::Angle(Angle::zero()),
            Value::Ratio(Ratio::one()),
            Value::Relative(Rel::one()),
            Value::Fraction(Fr::one()),
            Value::Color(Color::BLACK),
            Value::Symbol(Symbol::single("a")),
            Value::Version(Version::from_iter([1, 2])),
            Value::Str("a".into()),
            Value::Bytes(Bytes::new(vec![1])),
            Value::Label(Label::new(typst_utils::PicoStr::intern("a")).unwrap()),
            Value::Datetime(Datetime::from_ymd(2024, 1, 1).unwrap()),
            Value::Decimal(Decimal::ZERO),
            Value::Duration(Duration::from(time::Duration::ZERO)),
            Value::Content(Content::empty()),
            Value::Styles(Styles::new()),
            Value::Array(Array::new()),
            Value::Dict(Dict::new()),
            Value::Func(Type::of::<i64>().constructor().unwrap().clone()),
            Value::Args(Args::new(Span::detached(), [Value::Int(1)])),
            Value::Type(Type::of::<i64>()),
            Value::Module(Module::new("m", Scope::new())),
            Value::dynamic(Regex::new("a").unwrap()),
        ]
    }

    /// Guards the conversion table against drift: a type pattern must accept
    /// exactly what a native parameter of that type accepts.
    #[test]
    fn test_type_patterns_cast_like_native_parameters() {
        fn check<T: NativeType + FromValue>() {
            let pattern = Pattern::Type(Type::of::<T>());
            for value in samples() {
                assert_eq!(
                    pattern.cast(value.clone(), None).is_ok(),
                    T::from_value(value.clone()).is_ok(),
                    "{} as {}",
                    value.repr(),
                    Type::of::<T>().repr(),
                );
            }
        }

        // One line per `primitive!` cast in `value.rs`.
        check::<bool>();
        check::<i64>();
        check::<f64>();
        check::<Length>();
        check::<Angle>();
        check::<Ratio>();
        check::<Rel<Length>>();
        check::<Fr>();
        check::<Color>();
        check::<Gradient>();
        check::<Tiling>();
        check::<Symbol>();
        check::<Version>();
        check::<Str>();
        check::<Bytes>();
        check::<Label>();
        check::<Datetime>();
        check::<Decimal>();
        check::<Duration>();
        check::<Content>();
        check::<Styles>();
        check::<Array>();
        check::<Dict>();
        check::<Func>();
        check::<Args>();
        check::<Type>();
        check::<Module>();
        check::<NoneValue>();
        check::<AutoValue>();

        let source = include_str!("value.rs");
        let casts = source.matches("\nprimitive! {").count();
        assert_eq!(casts, 27, "update the checks above for new `primitive!` casts");
    }

    /// Guards the conversions that function types rely on: a type converts
    /// another exactly if a type pattern converts its values. Conversions to
    /// functions are left out, as they fail for some values of a type.
    #[test]
    fn test_converts_matches_cast() {
        for target in samples() {
            let to = target.ty();
            if to == Type::of::<Func>() {
                continue;
            }
            let pattern = Pattern::Type(to.clone());
            for value in samples() {
                let converted = !pattern.test(&value, None)
                    && pattern.cast(value.clone(), None).is_ok();
                assert_eq!(
                    converts(&to, &value.ty()),
                    converted,
                    "{} to {}",
                    value.ty().repr(),
                    to.repr(),
                );
            }
        }
    }
}
