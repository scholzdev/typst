use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use ecow::{EcoString, EcoVec, eco_format};
use rustc_hash::FxHashMap;
use typst_syntax::{Span, SyntaxNode};

use crate::diag::{StrResult, bail};
use crate::foundations::{Binding, Repr, Scope, Str, Value, repr};

/// An enum defined in Typst code with `let enum`.
///
/// Two enums are the same if they come from the same definition with the same
/// captured values. Evaluating a definition twice thus yields the same enum,
/// while two definitions with the same name and variants yield different ones.
#[derive(Clone)]
pub struct EnumType(Arc<Inner>);

/// The shared representation of an enum.
struct Inner {
    /// The hash of the definition, which identifies the enum.
    hash: u128,
    /// The definition.
    def: EnumTypeDef,
    /// The variants, by name. Set when the enum is created, so that its body
    /// can already refer to them.
    variants: OnceLock<Scope>,
    /// The variants and the bindings of the body. Set once the body is
    /// evaluated.
    scope: OnceLock<Scope>,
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
}

/// A variant in the definition of an enum.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct EnumVariantDef {
    /// The variant's name.
    pub name: EcoString,
    /// The span of the variant in the definition.
    pub span: Span,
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
            for (index, variant) in ty.variants().iter().enumerate() {
                let value = Value::Variant(EnumVariant { ty: ty.clone(), index });
                scope.bind(variant.name.clone(), Binding::new(value, variant.span));
            }
            scope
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
        self.0.scope.get().or(self.0.variants.get()).unwrap()
    }

    /// The variant with the given name.
    pub fn variant(&self, name: &str) -> Option<EnumVariant> {
        let index = self.variants().iter().position(|variant| variant.name == name)?;
        Some(EnumVariant { ty: self.clone(), index })
    }

    /// The values of all variants, in definition order.
    pub fn variant_values(&self) -> impl ExactSizeIterator<Item = EnumVariant> + '_ {
        (0..self.variants().len()).map(|index| EnumVariant { ty: self.clone(), index })
    }

    /// The variants' names for diagnostics, like "`info`, `warning`, and
    /// `error`".
    pub fn variant_list(&self) -> String {
        let names: Vec<_> =
            self.variants().iter().map(|v| eco_format!("`{}`", v.name)).collect();
        repr::separated_list(&names, "and")
    }

    /// Stores the bindings of the definition's body. They join the variants
    /// in the enum's scope.
    ///
    /// The body follows from the definition, so if the enum already has a body
    /// from an earlier evaluation of the same definition, it is kept.
    pub fn set_body(&self, body: Scope) {
        self.0.scope.get_or_init(|| {
            let mut scope = self.0.variants.get().unwrap().clone();
            for (name, binding) in body.iter() {
                scope.bind(name.clone(), binding.clone());
            }
            scope
        });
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

/// A variant of an enum defined with `let enum`, like `art.info`.
///
/// Variants are plain values, not content. Two variants are equal if they are
/// the same variant of the same enum.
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
