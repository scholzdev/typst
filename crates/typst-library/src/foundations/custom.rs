use std::fmt::{self, Debug, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use ecow::{EcoString, EcoVec};
use rustc_hash::FxHashMap;
use typst_syntax::{Span, SyntaxNode};

use crate::foundations::{Func, Pattern, Scope, Value};

/// A type defined in Typst code with `let type`.
///
/// Two types are the same if they come from the same definition with the same
/// captured values and the same evaluated defaults and hints. Evaluating a
/// definition twice thus yields the same type.
#[derive(Clone)]
pub struct CustomType(Arc<Repr>);

/// The shared representation of a custom type.
struct Repr {
    /// The hash of the definition, which identifies the type.
    hash: u128,
    /// The definition.
    def: CustomTypeDef,
    /// What the definition's body defines. Set once the body is evaluated,
    /// which happens after the type exists so that the body can refer to it.
    body: OnceLock<CustomBody>,
}

/// The definition of a custom type, which identifies it.
#[derive(Hash)]
pub struct CustomTypeDef {
    /// The type's name.
    pub name: EcoString,
    /// The type's fields, in definition order.
    pub fields: EcoVec<CustomField>,
    /// The syntax node of the definition.
    pub node: SyntaxNode,
    /// Values captured from outer scopes.
    pub captured: Scope,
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
            .or_insert_with(|| Self(Arc::new(Repr { hash, def, body: OnceLock::new() })))
            .clone()
    }

    /// The type's name.
    pub fn name(&self) -> &str {
        &self.0.def.name
    }

    /// The type's fields, in definition order.
    pub fn fields(&self) -> &[CustomField] {
        &self.0.def.fields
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
