use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use comemo::Track;
use ecow::{EcoString, EcoVec, eco_format};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;
use typst_syntax::{Span, Spanned, SyntaxNode};

use crate::diag::{At, HintedStrResult, SourceResult, StrResult, Tracepoint, bail};
use crate::engine::Engine;
use crate::foundations::{
    Args, CastInfo, ClosureParamInfo, Construct, Content, Context, Dict, Element,
    EnumType, FieldAccessError, FromValue, Func, IntoValue, NativeElement, Packed,
    ParamInfo, Pattern, Reflect, Repr, Scope, Selector, ShowFn, Style, StyleChain,
    Styles, Synthesize, Type, Value, elem, repr,
};
use crate::text::TextElem;

/// A type declared in Typst code with `type`.
///
/// Two types are the same if they come from the same declaration with the same
/// captured values among the same neighboring declarations. Evaluating a
/// declaration twice thus yields the same type.
#[derive(Clone)]
pub struct CustomType(Arc<Inner>);

/// The shared representation of a custom type.
struct Inner {
    /// The hash of the definition, which identifies the type.
    hash: u128,
    /// The definition.
    def: CustomTypeDef,
    /// The fields. Set once they are evaluated, which happens after the type
    /// exists so that their type hints can refer to it.
    fields: OnceLock<EcoVec<CustomField>>,
    /// What the definition's body defines. Set once the body is evaluated,
    /// which happens after the type exists so that the body can refer to it.
    body: OnceLock<CustomBody>,
}

/// The definition of a custom type, which identifies it.
#[derive(Hash)]
pub struct CustomTypeDef {
    /// The type's name.
    pub name: EcoString,
    /// The syntax node of the definition.
    pub node: SyntaxNode,
    /// Values captured from outer scopes.
    pub captured: Scope,
    /// The hash of the declarations in the same block, which the fields and
    /// body can refer to before they are evaluated.
    pub group: u128,
    /// The enum the type is a variant of and the variant's index, if the type
    /// is a variant with fields.
    pub owner: Option<(EnumType, usize)>,
    /// Whether the type is a record, whose instances are plain values instead
    /// of content.
    pub record: bool,
}

/// A field of a custom type.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct CustomField {
    /// The field's name.
    pub name: EcoString,
    /// The field's type hint, if any.
    pub hint: Option<Pattern>,
    /// The field's default value, already cast through its hint. Fields
    /// without one are required and positional, fields with one are named and
    /// settable.
    pub default: Option<Value>,
    /// Whether the field is positional and typed as `T?`, so that it can be
    /// left out and is `none` then.
    pub optional: bool,
    /// Whether a field without a default takes a positional argument, as one
    /// declared like `_ x: int` or without a type does. Otherwise, it must be
    /// passed by name.
    pub positional: bool,
    /// The span of the field's parameter.
    pub span: Span,
}

/// What the body of a custom type definition defines.
#[derive(Debug, Default)]
pub struct CustomBody {
    /// The bindings of the body, which form the type's scope.
    pub scope: Scope,
    /// The default show rule, if the body has one.
    pub show: Option<Func>,
}

impl CustomType {
    /// Creates the type for a definition.
    ///
    /// Types are interned: a definition that was seen before yields the
    /// existing type. Values in a type's body usually refer to the type
    /// itself, so a type is never freed. Interning bounds this to one type per
    /// distinct definition instead of one per evaluation.
    pub fn new(def: CustomTypeDef) -> Self {
        static TYPES: LazyLock<Mutex<FxHashMap<u128, CustomType>>> =
            LazyLock::new(Default::default);

        let hash = typst_utils::hash128(&def);
        TYPES
            .lock()
            .unwrap()
            .entry(hash)
            .or_insert_with(|| {
                Self(Arc::new(Inner {
                    hash,
                    def,
                    fields: OnceLock::new(),
                    body: OnceLock::new(),
                }))
            })
            .clone()
    }

    /// The type's name.
    pub fn name(&self) -> &str {
        &self.0.def.name
    }

    /// The type's fields, in definition order. Empty until they are
    /// evaluated.
    pub fn fields(&self) -> &[CustomField] {
        self.0.fields.get().map_or(&[], |fields| fields)
    }

    /// Stores the evaluated fields.
    ///
    /// Like the body, the fields follow from the definition, so fields from an
    /// earlier evaluation of the same definition are kept.
    pub fn set_fields(&self, fields: EcoVec<CustomField>) {
        self.0.fields.get_or_init(|| fields);
    }

    /// Fails if the type's fields are not evaluated yet, because its
    /// declaration further down was not reached yet.
    fn check_declared(&self) -> HintedStrResult<()> {
        if self.0.fields.get().is_none() {
            bail!(
                "{} is used before its declaration", self.name();
                hint: "before its declaration, a type can only be referred to, \
                       as in a type hint or a function that runs later"
            );
        }
        Ok(())
    }

    /// Whether the type is a record, declared with `record`.
    pub fn is_record(&self) -> bool {
        self.0.def.record
    }

    /// The span of the type's definition.
    pub fn span(&self) -> Span {
        self.0.def.node.span()
    }

    /// The type's scope, which holds the bindings of its body.
    pub fn scope(&self) -> &Scope {
        static EMPTY: LazyLock<Scope> = LazyLock::new(Scope::new);
        self.0.body.get().map_or(&EMPTY, |body| &body.scope)
    }

    /// The enum the type is a variant of and the variant's index, if the type
    /// is a variant with fields.
    pub fn owner(&self) -> Option<(&EnumType, usize)> {
        self.0.def.owner.as_ref().map(|(enum_, index)| (enum_, *index))
    }

    /// The type of the type's instances: the enum for a variant with fields,
    /// else the type itself.
    pub fn instance_type(&self) -> Type {
        match self.owner() {
            Some((enum_, _)) => Type::from(enum_.clone()),
            None => Type::from(self.clone()),
        }
    }

    /// The default show rule of the type, if its body defines one.
    pub fn show(&self) -> Option<&Func> {
        self.0.body.get()?.show.as_ref()
    }

    /// Stores what the body of the definition defines.
    ///
    /// The body follows from the definition, so if the type already has a
    /// body from an earlier evaluation of the same definition, it is kept.
    pub fn set_body(&self, body: CustomBody) {
        self.0.body.get_or_init(|| body);
    }
}

impl Debug for CustomType {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "CustomType({})", self.name())
    }
}

impl PartialEq for CustomType {
    fn eq(&self, other: &Self) -> bool {
        self.0.hash == other.0.hash
    }
}

impl Eq for CustomType {}

impl Hash for CustomType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.0.hash);
    }
}

impl CustomType {
    /// The index of the field with the given name.
    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.fields().iter().position(|field| field.name == name)
    }

    /// The type's constructor parameters, for documentation and the IDE.
    pub fn params(&self) -> impl Iterator<Item = ParamInfo> + '_ {
        self.fields().iter().map(|field| {
            let info = match &field.default {
                Some(default) => ClosureParamInfo::Named {
                    name: field.name.clone(),
                    default: default.clone(),
                    hint: field.hint.clone(),
                },
                None if field.positional => ClosureParamInfo::Pos {
                    name: Some(field.name.clone()),
                    hint: field.hint.clone(),
                    by_name: true,
                    optional: field.optional,
                },
                None => ClosureParamInfo::NamedRequired {
                    name: field.name.clone(),
                    hint: field.hint.clone(),
                },
            };
            ParamInfo::Closure(Spanned::new(info, field.span))
        })
    }

    /// Creates an instance of the type from constructor arguments.
    ///
    /// Positional fields can also be passed by name, the others must be. Each
    /// value is cast through the field's type hint.
    pub fn construct(
        &self,
        args: &mut Args,
        styles: Option<StyleChain>,
    ) -> SourceResult<Value> {
        self.check_declared().at(args.span)?;

        // A positional field can also be passed by name, and one typed as `T?`
        // can be left out. Positional arguments go to the positional fields
        // that are not passed by name, in order. The optional ones come last,
        // so they get what is left.
        let mut values = EcoVec::with_capacity(self.fields().len());
        for field in self.fields() {
            let value = if field.default.is_some()
                || !field.positional
                || is_named(args, &field.name)
            {
                let value = args
                    .named::<Spanned<Value>>(&field.name)?
                    .map(|arg| field.cast(arg.v, styles).at(arg.span))
                    .transpose()?;
                if value.is_none() && field.default.is_none() {
                    bail!(
                        args.span,
                        "missing argument: {}", field.name;
                        hint: "pass it by name, as in `{}: ..`", field.name
                    );
                }
                value
            } else if field.optional && !args.items.iter().any(|arg| arg.name.is_none()) {
                Some(Value::None)
            } else {
                let arg = args.expect::<Spanned<Value>>(&field.name)?;
                Some(field.cast(arg.v, styles).at(arg.span)?)
            };
            values.push(value);
        }

        if self.is_record() {
            // Fields with a default are plain defaults, not settable.
            let values = self
                .fields()
                .iter()
                .zip(values)
                .map(|(field, value)| value.or_else(|| field.default.clone()).unwrap())
                .collect();
            return Ok(Value::Record(Record { ty: self.clone(), values }));
        }

        Ok(Value::Content(
            CustomElem::new(self.clone(), values).pack().spanned(args.span),
        ))
    }

    /// Creates the styles of a set rule on the type.
    ///
    /// Only the named fields are settable. Each value is cast through the
    /// field's type hint.
    pub fn set(
        &self,
        mut args: Args,
        styles: Option<StyleChain>,
    ) -> SourceResult<Styles> {
        self.check_declared().at(args.span)?;
        if self.is_record() {
            bail!(
                args.span,
                "records have no settable fields";
                hint: "{} is a record, so it cannot be used in a set rule", self.name()
            );
        }
        let mut set = Styles::new();
        for (index, field) in self.fields().iter().enumerate() {
            if field.default.is_none() {
                if let Some(arg) =
                    args.items.iter().find(|arg| arg.name.as_deref() == Some(&field.name))
                {
                    bail!(
                        arg.span,
                        "cannot set required field `{}` of {}", field.name, self.name();
                        hint: "only fields with a default value can be set"
                    );
                }
                continue;
            }
            if let Some(arg) = args.named::<Spanned<Value>>(&field.name)? {
                let value = field.cast(arg.v, styles).at(arg.span)?;
                let property = CustomProperty { ty: self.clone(), field: index, value };
                set.set(CustomElem::property, Some(property));
            }
        }
        args.finish()?;
        Ok(set)
    }

    /// A selector for the instances of the type.
    pub fn select(&self) -> Selector {
        self.select_where(Dict::new()).unwrap()
    }

    /// A selector for the instances of the type whose fields have the given
    /// values.
    pub fn select_where(&self, fields: Dict) -> StrResult<Selector> {
        let mut dict = SmallVec::new();
        dict.push((CUSTOM_TYPE_ID, Value::Type(Type::from(self.clone()))));
        for (key, value) in fields {
            let id =
                self.field_index(&key).and_then(custom_field_id).ok_or_else(|| {
                    eco_format!("type `{}` does not have field `{}`", self.name(), key)
                })?;
            dict.push((id, value));
        }
        Ok(Selector::Elem(CustomElem::ELEM, Some(dict)))
    }

    /// The index of the settable field with the given name.
    pub fn settable_index(&self, name: &str) -> Option<usize> {
        self.field_index(name)
            .filter(|&index| self.fields()[index].default.is_some())
    }

    /// The value of a settable field for a style chain: the innermost value set
    /// with a set rule or the field's default.
    ///
    /// An unset rule for the field hides the set rules further out. All custom
    /// types share one property, so the rule's type and field decide this.
    pub fn resolve(&self, index: usize, styles: StyleChain) -> Value {
        let mut revoked = Vec::new();
        styles
            .entries()
            .map_while(|style| match &**style {
                Style::Revoke(revoke) if revoke.unsets_custom(self, index) => None,
                Style::Revoke(revoke) => {
                    revoke.collect_rule(&mut revoked);
                    Some(None)
                }
                style => Some(style.property().filter(|p| !p.is_revoked(&revoked))),
            })
            .flatten()
            .filter_map(|property| property.get(CustomElem::property)?.as_ref())
            .find(|property| property.ty == *self && property.field == index)
            .map(|property| property.value.clone())
            .or_else(|| self.fields()[index].default.clone())
            .unwrap_or_default()
    }
}

/// Whether the arguments contain a named argument with the given name.
fn is_named(args: &Args, name: &str) -> bool {
    args.items.iter().any(|arg| arg.name.as_deref() == Some(name))
}

impl CustomField {
    /// Casts a value for this field through its type hint.
    fn cast(&self, value: Value, styles: Option<StyleChain>) -> HintedStrResult<Value> {
        match &self.hint {
            Some(hint) => hint.cast(value, styles),
            None => Ok(value),
        }
    }
}

/// An instance of a custom type.
///
/// All custom types share this element. It carries the type and the values of
/// the type's fields, so that set rules, show rules, selectors, and
/// introspection work for custom types without changes.
#[elem(Construct, Locatable, Synthesize, Repr, PartialEq)]
pub struct CustomElem {
    /// The type of the instance.
    #[required]
    #[internal]
    pub ty: CustomType,

    /// The values of the fields, in definition order. A settable field that
    /// was not given has no value until the instance is synthesized.
    #[required]
    #[internal]
    pub values: EcoVec<Option<Value>>,

    /// The values set with set rules on custom types.
    #[internal]
    #[ghost]
    pub property: Option<CustomProperty>,
}

/// An instance of a record: a plain, immutable value that holds the type and
/// the values of its fields in definition order.
#[derive(Clone, PartialEq, Hash)]
pub struct Record {
    /// The record type.
    pub ty: CustomType,
    /// The values of the fields.
    pub values: EcoVec<Value>,
}

impl Record {
    /// Reads a field by name.
    pub fn field(&self, name: &str) -> StrResult<Value> {
        match self.ty.field_index(name) {
            Some(index) => Ok(self.values[index].clone()),
            None => {
                let fields: Vec<_> = self
                    .ty
                    .fields()
                    .iter()
                    .map(|f| eco_format!("`{}`", f.name))
                    .collect();
                bail!(
                    "record {} does not have field `{name}` (it has {})",
                    self.ty.name(),
                    repr::separated_list(&fields, "and"),
                )
            }
        }
    }
}

impl Debug for Record {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "Record({})", self.ty.name())
    }
}

impl Repr for Record {
    fn repr(&self) -> EcoString {
        let fields: Vec<_> = self
            .ty
            .fields()
            .iter()
            .zip(&self.values)
            .map(|(field, value)| eco_format!("{}: {}", field.name, value.repr()))
            .collect();
        eco_format!("{}{}", self.ty.name(), repr::pretty_array_like(&fields, false))
    }
}

/// A value set with a set rule on a field of a custom type.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct CustomProperty {
    /// The type whose field is set.
    pub ty: CustomType,
    /// The index of the field.
    pub field: usize,
    /// The value of the field.
    pub value: Value,
}

/// The field ID under which the type of an instance can be read with
/// [`Content::get`].
pub const CUSTOM_TYPE_ID: u8 = 0;

/// The field ID under which the field with the given index can be read with
/// [`Content::get`]. The IDs follow [`CUSTOM_TYPE_ID`].
pub fn custom_field_id(index: usize) -> Option<u8> {
    u8::try_from(index + 1).ok().filter(|&id| id < 255)
}

/// The representation of a selector for a custom type, if the fields of an
/// element selector are those of one.
pub fn custom_selector_repr(fields: &[(u8, Value)]) -> Option<EcoString> {
    let [(CUSTOM_TYPE_ID, Value::Type(ty)), rest @ ..] = fields else { return None };
    let custom = ty.to_custom()?;
    if rest.is_empty() {
        return Some(custom.name().into());
    }
    let dict = rest
        .iter()
        .map(|(id, value)| {
            let field = custom.fields().get(usize::from(*id).checked_sub(1)?)?;
            Some((field.name.clone().into(), value.clone()))
        })
        .collect::<Option<Dict>>()?;
    Some(eco_format!("{}.where{}", custom.name(), dict.repr()))
}

impl Packed<CustomElem> {
    /// The type of the instance as a type value.
    pub fn ty_value(&self) -> Type {
        Type::from(self.ty.clone())
    }

    /// Reads a field by the ID [`custom_field_id`] assigns it.
    ///
    /// A settable field without a value is resolved from the styles, if any.
    pub fn get(
        &self,
        id: u8,
        styles: Option<StyleChain>,
    ) -> Result<Value, FieldAccessError> {
        if id == CUSTOM_TYPE_ID {
            return Ok(Value::Type(self.ty_value()));
        }

        let index = usize::from(id) - 1;
        match (self.values.get(index), styles) {
            (None, _) => Err(FieldAccessError::Unknown),
            (Some(Some(value)), _) => Ok(value.clone()),
            (Some(None), Some(styles)) => Ok(self.ty.resolve(index, styles)),
            (Some(None), None) => Err(FieldAccessError::Unset),
        }
    }

    /// Reads a field by name.
    pub fn get_by_name(&self, name: &str) -> Result<Value, FieldAccessError> {
        let index = self.ty.field_index(name).ok_or(FieldAccessError::Unknown)?;
        self.values[index].clone().ok_or(FieldAccessError::Unset)
    }

    /// Whether the field with the given name has a value.
    pub fn has(&self, name: &str) -> bool {
        self.ty
            .field_index(name)
            .is_some_and(|index| self.values[index].is_some())
    }

    /// The fields that have a value, by name.
    pub fn fields(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.ty
            .fields()
            .iter()
            .zip(&self.values)
            .filter_map(|(field, value)| Some((field.name.as_str(), value.as_ref()?)))
    }
}

impl Construct for CustomElem {
    fn construct(_: &mut Engine, args: &mut Args) -> SourceResult<Content> {
        bail!(args.span, "cannot be constructed manually");
    }
}

impl Synthesize for Packed<CustomElem> {
    fn synthesize(&mut self, _: &mut Engine, styles: StyleChain) -> SourceResult<()> {
        if self.values.iter().any(Option::is_none) {
            let ty = self.ty.clone();
            for (index, value) in self.values.make_mut().iter_mut().enumerate() {
                if value.is_none() {
                    *value = Some(ty.resolve(index, styles));
                }
            }
        }
        Ok(())
    }
}

impl PartialEq for CustomElem {
    fn eq(&self, other: &Self) -> bool {
        self.ty == other.ty && self.values == other.values
    }
}

impl Repr for CustomElem {
    fn repr(&self) -> EcoString {
        let fields: Vec<_> = self
            .ty
            .fields()
            .iter()
            .zip(&self.values)
            .filter_map(|(field, value)| {
                Some(eco_format!("{}: {}", field.name, value.as_ref()?.repr()))
            })
            .collect();
        eco_format!("{}{}", self.ty.name(), repr::pretty_array_like(&fields, false))
    }
}

/// The built-in show rule of custom types: the type's default show rule if it
/// has one, or else the instance's representation.
pub const CUSTOM_RULE: ShowFn<CustomElem> = |elem, engine, styles| {
    let Some(show) = elem.ty.show() else {
        return Ok(TextElem::packed(elem.repr()));
    };

    let context = Context::new(elem.location(), Some(styles));
    let point = || Tracepoint::Show(elem.ty.name().into());
    Ok(show
        .call_traced(engine, context.track(), [elem.clone().pack()], point, elem.span())?
        .display())
};

/// The function of a piece of content, as returned by its `func` method.
pub enum ContentFunc {
    /// The element function of native content.
    Elem(Element),
    /// The custom type of an instance.
    Custom(Type),
}

impl Reflect for ContentFunc {
    fn input() -> CastInfo {
        Func::input() + Type::input()
    }

    fn output() -> CastInfo {
        Func::output() + Type::output()
    }

    fn castable(value: &Value) -> bool {
        Func::castable(value) || Type::castable(value)
    }
}

impl IntoValue for ContentFunc {
    fn into_value(self) -> Value {
        match self {
            Self::Elem(elem) => elem.into_value(),
            Self::Custom(ty) => ty.into_value(),
        }
    }
}

/// A selector for the instances of a custom type, cast from the type or its
/// constructor, or for the instances of an enum's variants with fields, cast
/// from the enum.
///
/// Parameters that accept an element function and a selector, like the key of
/// a counter, try this first, so that a custom type is not rejected as a
/// function that is not an element.
pub struct CustomTypeSelector(pub Selector);

impl Reflect for CustomTypeSelector {
    fn input() -> CastInfo {
        Func::input()
    }

    fn output() -> CastInfo {
        Selector::output()
    }

    fn castable(value: &Value) -> bool {
        match value {
            Value::Type(ty) => ty.to_custom().is_some() || ty.to_enum().is_some(),
            Value::Func(func) => func.to_custom().is_some(),
            _ => false,
        }
    }
}

impl FromValue for CustomTypeSelector {
    fn from_value(value: Value) -> HintedStrResult<Self> {
        if let Value::Type(ty) = &value
            && let Some(enum_) = ty.to_enum()
        {
            return Ok(Self(enum_.select()?));
        }
        if !Self::castable(&value) {
            return Err(Self::error(&value));
        }
        Ok(Self(value.cast::<Func>()?.to_custom().unwrap().select()))
    }
}
