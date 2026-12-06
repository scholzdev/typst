use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use ecow::{EcoString, EcoVec, eco_format};
use rustc_hash::FxHashMap;
use typst_syntax::{Span, SyntaxNode};

use crate::diag::{HintedStrResult, HintedString, StrResult, bail};
use crate::foundations::{
    Binding, CustomBody, CustomType, CustomTypeDef, Func, Repr, Scope, Selector, Str,
    Type, Value, repr,
};

/// An enum declared in Typst code with `enum`.
///
/// Two enums are the same if they come from the same declaration with the same
/// captured values among the same neighboring declarations. Evaluating a
/// declaration twice thus yields the same enum, while two declarations with
/// the same name and variants yield different ones.
#[derive(Clone)]
pub struct EnumType(Arc<Inner>);

/// The shared representation of an enum.
struct Inner {
    /// The hash of the definition, which identifies the enum.
    hash: u128,
    /// The definition.
    def: EnumTypeDef,
    /// The variants. Set when the enum is created, so that its body can
    /// already refer to them.
    variants: OnceLock<Variants>,
    /// The variants and the bindings of the body. Set once the body is
    /// evaluated.
    scope: OnceLock<Scope>,
}

/// The variants of an enum as values.
struct Variants {
    /// The variants by name: unit variants as [`EnumVariant`]s, variants with
    /// fields as the types of their instances.
    scope: Scope,
    /// The types of the variants with fields, by variant index.
    types: Vec<Option<CustomType>>,
}

/// The definition of an enum, which identifies it.
#[derive(Hash)]
pub struct EnumTypeDef {
    /// The enum's name.
    pub name: EcoString,
    /// The enum's variants, in definition order.
    pub variants: EcoVec<EnumVariantDef>,
    /// The syntax node of the definition.
    pub node: SyntaxNode,
    /// Values captured from outer scopes.
    pub captured: Scope,
    /// The hash of the declarations in the same block, which the variants'
    /// fields and the body can refer to before they are evaluated.
    pub group: u128,
}

/// A variant in the definition of an enum.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct EnumVariantDef {
    /// The variant's name.
    pub name: EcoString,
    /// Whether the variant has a parameter list. A variant with fields behaves
    /// like a type declared with `type`, whose fields are evaluated later.
    pub has_fields: bool,
    /// The syntax node of the variant in the definition.
    pub node: SyntaxNode,
}

impl EnumVariantDef {
    /// The span of the variant in the definition.
    pub fn span(&self) -> Span {
        self.node.span()
    }
}

impl EnumType {
    /// Creates the enum for a definition.
    ///
    /// Enums are interned like custom types: a definition that was seen
    /// before yields the existing enum.
    pub fn new(def: EnumTypeDef) -> Self {
        static ENUMS: LazyLock<Mutex<FxHashMap<u128, EnumType>>> =
            LazyLock::new(Default::default);

        let hash = typst_utils::hash128(&def);
        let mut enums = ENUMS.lock().unwrap();
        let ty = enums
            .entry(hash)
            .or_insert_with(|| {
                Self(Arc::new(Inner {
                    hash,
                    def,
                    variants: OnceLock::new(),
                    scope: OnceLock::new(),
                }))
            })
            .clone();
        drop(enums);

        ty.0.variants.get_or_init(|| {
            let mut scope = Scope::new();
            let mut types = Vec::with_capacity(ty.variants().len());
            for (index, variant) in ty.variants().iter().enumerate() {
                let custom = variant.has_fields.then(|| {
                    CustomType::new(CustomTypeDef {
                        name: eco_format!("{}.{}", ty.name(), variant.name),
                        node: variant.node.clone(),
                        captured: Scope::new(),
                        group: 0,
                        owner: Some((ty.clone(), index)),
                        record: false,
                    })
                });
                let value = match &custom {
                    Some(custom) => Value::Type(Type::from(custom.clone())),
                    None => Value::Variant(EnumVariant { ty: ty.clone(), index }),
                };
                scope.bind(variant.name.clone(), Binding::new(value, variant.span()));
                types.push(custom);
            }
            Variants { scope, types }
        });

        ty
    }

    /// The enum's name.
    pub fn name(&self) -> &str {
        &self.0.def.name
    }

    /// The enum's variants, in definition order.
    pub fn variants(&self) -> &[EnumVariantDef] {
        &self.0.def.variants
    }

    /// The span of the enum's definition.
    pub fn span(&self) -> Span {
        self.0.def.node.span()
    }

    /// The enum's scope: its variants and the bindings of its body.
    pub fn scope(&self) -> &Scope {
        self.0.scope.get().unwrap_or_else(|| &self.variants_inner().scope)
    }

    /// The variants as values.
    fn variants_inner(&self) -> &Variants {
        self.0.variants.get().unwrap()
    }

    /// The index of the variant with the given name.
    pub fn variant_index(&self, name: &str) -> Option<usize> {
        self.variants().iter().position(|variant| variant.name == name)
    }

    /// The type of the instances of the variant with the given index, if the
    /// variant has fields.
    pub fn variant_type(&self, index: usize) -> Option<&CustomType> {
        self.variants_inner().types.get(index)?.as_ref()
    }

    /// The types of the variants with fields, in definition order.
    pub fn variant_types(&self) -> impl Iterator<Item = &CustomType> {
        self.variants_inner().types.iter().flatten()
    }

    /// The value of the variant with the given index: an [`EnumVariant`] for a
    /// unit variant and the type of its instances for a variant with fields.
    pub fn variant_value(&self, index: usize) -> Value {
        match self.variant_type(index) {
            Some(custom) => Value::Type(Type::from(custom.clone())),
            None => Value::Variant(EnumVariant { ty: self.clone(), index }),
        }
    }

    /// The values of all variants, in definition order.
    pub fn variant_values(&self) -> impl ExactSizeIterator<Item = Value> + '_ {
        (0..self.variants().len()).map(|index| self.variant_value(index))
    }

    /// How a match arm handling the variant with the given index starts, like
    /// `art.info` or `form.circle(..)`.
    pub fn variant_pattern(&self, index: usize) -> EcoString {
        let name = &self.variants()[index].name;
        match self.variant_type(index) {
            Some(_) => eco_format!("{}.{name}(..)", self.name()),
            None => eco_format!("{}.{name}", self.name()),
        }
    }

    /// A selector for the instances of all variants with fields. Unit
    /// variants are not content, so they cannot be selected.
    pub fn select(&self) -> HintedStrResult<Selector> {
        let selectors: EcoVec<_> = self.variant_types().map(CustomType::select).collect();
        match selectors.len() {
            0 => bail!(
                "enum {} has no variants with fields", self.name();
                hint: "only the instances of variants with fields are content"
            ),
            1 => Ok(selectors.into_iter().next().unwrap()),
            _ => Ok(Selector::Or(selectors)),
        }
    }

    /// The error for `where` on the enum, which is not a variant.
    #[cold]
    pub fn where_error(&self) -> HintedString {
        let mut error = HintedString::from(eco_format!(
            "enum {} does not have a variant `where`",
            self.name()
        ));
        match self.variant_types().next() {
            Some(custom) => error.hint(eco_format!(
                "to select the instances of a variant with certain fields, call \
                 `where` on the variant, like `{}.where(..)`",
                custom.name()
            )),
            None => error.hint("only the instances of variants with fields are content"),
        }
        error
    }

    /// The variants' names for diagnostics, like "`info`, `warning`, and
    /// `error`".
    pub fn variant_list(&self) -> String {
        let names: Vec<_> =
            self.variants().iter().map(|v| eco_format!("`{}`", v.name)).collect();
        repr::separated_list(&names, "and")
    }

    /// Stores what the definition's body defines. Its bindings join the
    /// variants in the enum's scope, and its default show rule becomes that of
    /// every variant with fields.
    ///
    /// The body follows from the definition, so if the enum already has a body
    /// from an earlier evaluation of the same definition, it is kept.
    pub fn set_body(&self, body: Scope, show: Option<Func>) {
        self.0.scope.get_or_init(|| {
            let mut scope = self.variants_inner().scope.clone();
            for (name, binding) in body.iter() {
                scope.bind(name.clone(), binding.clone());
            }
            scope
        });
        for custom in self.variant_types() {
            custom.set_body(CustomBody { scope: Scope::new(), show: show.clone() });
        }
    }
}

impl Debug for EnumType {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "EnumType({})", self.name())
    }
}

impl PartialEq for EnumType {
    fn eq(&self, other: &Self) -> bool {
        self.0.hash == other.0.hash
    }
}

impl Eq for EnumType {}

impl Hash for EnumType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.0.hash);
    }
}

/// A variant without fields of an enum declared with `enum`, like
/// `art.info`.
///
/// Such variants are plain values, not content. Two variants are equal if they
/// are the same variant of the same enum. Variants with fields are types
/// instead, whose instances are content like those of types declared with
/// `type`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct EnumVariant {
    /// The enum the variant belongs to.
    ty: EnumType,
    /// The index of the variant in the enum's definition.
    index: usize,
}

impl EnumVariant {
    /// The enum the variant belongs to.
    pub fn enum_type(&self) -> &EnumType {
        &self.ty
    }

    /// The variant's name.
    pub fn name(&self) -> &EcoString {
        &self.ty.variants()[self.index].name
    }

    /// The variant's index in the enum's definition.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Accesses a field of the variant. The only one is its `name`.
    pub fn field(&self, field: &str) -> StrResult<Value> {
        match field {
            "name" => Ok(Value::Str(Str::from(self.name().clone()))),
            _ => bail!("enum variant {} does not have field `{field}`", self.repr()),
        }
    }
}

impl Debug for EnumVariant {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "EnumVariant({}.{})", self.ty.name(), self.name())
    }
}

impl Repr for EnumVariant {
    fn repr(&self) -> EcoString {
        eco_format!("{}.{}", self.ty.name(), self.name())
    }
}
