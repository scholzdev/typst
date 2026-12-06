#[doc(inline)]
pub use typst_macros::{scope, ty};

use std::cmp::Ordering;
use std::fmt::{self, Debug, Display, Formatter};
use std::sync::LazyLock;

use ecow::{EcoString, eco_format};
use typst_utils::{DefSite, Static};

use crate::diag::{HintedStrResult, StrResult, bail};
use crate::foundations::{
    Array, AutoValue, BindingAccess, BindingGuard, CustomType, EnumType, Func,
    NativeFuncData, NoneValue, Repr, Scope, Since, Value, cast, func,
};

/// Describes a kind of value.
///
/// To style your document, you need to work with values of different kinds:
/// Lengths specifying the size of your elements, colors for your text and
/// shapes, and more. Typst categorizes these into clearly defined _types_ and
/// tells you where it expects which type of value.
///
/// Apart from basic types for numeric values and @int[typical] @float[types]
/// @str[known] @array[from] @dictionary[programming] languages, Typst provides
/// a special type for @content[_content._] A value of this type can hold
/// anything that you can enter into your document: Text, elements like headings
/// and shapes, and style information.
///
/// = Example <example>
/// ```example
/// #let x = 10
/// #if type(x) == int [
///   #x is an integer!
/// ] else [
///   #x is another value...
/// ]
///
/// An image is of type
/// #type(image("glacier.jpg")).
/// ```
///
/// The type of `{10}` is `int`. Now, what is the type of `int` or even `type`?
///
/// ```example
/// #type(int) \
/// #type(type)
/// ```
///
/// Unlike other types like `int`, @none[none] and @auto[auto] do not have a
/// name representing them. To test if a value is one of these, compare your
/// value to them directly, e.g:
///
/// ```example
/// #let val = none
/// #if val == none [
///   Yep, it's none.
/// ]
/// ```
///
/// Note that `type` will return @content for all document elements. To
/// programmatically determine which kind of content you are dealing with, see
/// @content.func.
#[ty(scope, cast, since = "0.8.0")]
#[derive(Clone, Eq, PartialEq, Hash)]
pub struct Type(TypeInner);

/// The two kinds of types.
#[derive(Clone, Eq, PartialEq, Hash)]
enum TypeInner {
    /// A type defined in Rust.
    Native(Static<NativeTypeData>),
    /// A type declared in Typst code with `type`.
    Custom(CustomType),
    /// An enum declared in Typst code with `enum`.
    Enum(EnumType),
}

impl Type {
    /// Get the type for `T`.
    pub fn of<T: NativeType>() -> Self {
        T::ty()
    }

    /// The type's short name, how it is used in code (e.g. `str`).
    pub fn short_name(&self) -> &str {
        match &self.0 {
            TypeInner::Native(native) => native.name,
            TypeInner::Custom(custom) => custom.name(),
            TypeInner::Enum(enum_) => enum_.name(),
        }
    }

    /// The type's long name, for use in diagnostics (e.g. `string`).
    pub fn long_name(&self) -> &str {
        match &self.0 {
            TypeInner::Native(native) => native.long_name,
            TypeInner::Custom(custom) => custom.name(),
            TypeInner::Enum(enum_) => enum_.name(),
        }
    }

    /// The type's title case name, for use in documentation (e.g. `String`).
    pub fn title(&self) -> &str {
        match &self.0 {
            TypeInner::Native(native) => native.title,
            TypeInner::Custom(custom) => custom.name(),
            TypeInner::Enum(enum_) => enum_.name(),
        }
    }

    /// The version of Typst this type was introduced in.
    pub fn since(&self) -> Option<Since> {
        match &self.0 {
            TypeInner::Native(native) => native.since,
            TypeInner::Custom(_) | TypeInner::Enum(_) => None,
        }
    }

    /// Documentation for the type (as Markdown).
    pub fn docs(&self) -> &'static str {
        match &self.0 {
            TypeInner::Native(native) => native.docs,
            TypeInner::Custom(_) | TypeInner::Enum(_) => "",
        }
    }

    /// Where the type is defined in the Rust source code, if it is native.
    pub fn def_site(&self) -> Option<DefSite> {
        match &self.0 {
            TypeInner::Native(native) => Some(native.def_site),
            TypeInner::Custom(_) | TypeInner::Enum(_) => None,
        }
    }

    /// Search keywords for the type.
    pub fn keywords(&self) -> &'static [&'static str] {
        match &self.0 {
            TypeInner::Native(native) => native.keywords,
            TypeInner::Custom(_) | TypeInner::Enum(_) => &[],
        }
    }

    /// The type's definition, if it was defined in Typst code.
    pub fn to_custom(&self) -> Option<&CustomType> {
        match &self.0 {
            TypeInner::Custom(custom) => Some(custom),
            _ => None,
        }
    }

    /// The enum's definition, if this type is an enum declared with `enum`.
    pub fn to_enum(&self) -> Option<&EnumType> {
        match &self.0 {
            TypeInner::Enum(enum_) => Some(enum_),
            _ => None,
        }
    }

    /// This type's constructor function.
    pub fn constructor(&self) -> StrResult<Func> {
        match &self.0 {
            TypeInner::Native(native) => native
                .constructor
                .as_ref()
                .map(|lazy| Func::from(*lazy))
                .ok_or_else(|| eco_format!("type {self} does not have a constructor")),
            TypeInner::Custom(custom) => Ok(Func::from(custom.clone())),
            TypeInner::Enum(_) => bail!("enum {self} does not have a constructor"),
        }
    }

    /// The type's associated scope that holds sub-definitions.
    pub fn scope(&self) -> &Scope {
        match &self.0 {
            TypeInner::Native(native) => &native.0.scope,
            TypeInner::Custom(custom) => custom.scope(),
            TypeInner::Enum(enum_) => enum_.scope(),
        }
    }

    /// Get a field from this type's scope, if possible.
    pub fn field(
        &self,
        field: &str,
        guard: impl BindingGuard,
    ) -> HintedStrResult<&Value> {
        match self.scope().get(field) {
            Some(binding) => binding
                .read(guard)
                .or_cannot(format_args!("access field `{field}` on type {self}")),
            None => match &self.0 {
                TypeInner::Enum(enum_) if field == "where" => Err(enum_.where_error()),
                TypeInner::Enum(enum_) => bail!(
                    "enum {self} does not have a variant `{field}`";
                    hint: "the variants of {self} are {}",
                    enum_.variant_list()
                ),
                _ => bail!("type {self} does not contain field `{field}`"),
            },
        }
    }
}

#[scope]
#[allow(clippy::len_without_is_empty)] // `len` is a Typst method, not a Rust collection
impl Type {
    /// Determines a value's type.
    ///
    /// ```example
    /// #type(12) \
    /// #type(14.7) \
    /// #type("hello") \
    /// #type(<glacier>) \
    /// #type([Hi]) \
    /// #type(x => x + 1) \
    /// #type(type)
    /// ```
    #[func(constructor, since = "0.8.0")]
    pub fn construct(
        /// The value whose type's to determine.
        value: Value,
    ) -> Type {
        value.ty()
    }

    /// The variants of an enum declared with
    /// @reference:scripting:enums[`enum`], in declaration order. A variant
    /// with fields is listed as the type of its instances.
    ///
    /// ```example
    /// #enum level(low, high)
    /// #level.variants()
    /// ```
    #[func(since = "unreleased")]
    pub fn variants(&self) -> StrResult<Array> {
        let Some(enum_) = self.to_enum() else {
            bail!("type {self} is not an enum");
        };
        Ok(enum_.variant_values().collect())
    }

    /// The number of variants of an enum declared with
    /// @reference:scripting:enums[`enum`].
    ///
    /// ```example
    /// #enum level(low, high)
    /// #level.len()
    /// ```
    #[func(since = "unreleased")]
    pub fn len(&self) -> StrResult<usize> {
        let Some(enum_) = self.to_enum() else {
            bail!("type {self} is not an enum");
        };
        Ok(enum_.variants().len())
    }
}

impl Debug for Type {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "Type({})", self.long_name())
    }
}

impl Repr for Type {
    fn repr(&self) -> EcoString {
        if *self == Type::of::<AutoValue>() {
            "type(auto)"
        } else if *self == Type::of::<NoneValue>() {
            "type(none)"
        } else {
            self.short_name()
        }
        .into()
    }
}

impl Display for Type {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        f.pad(self.long_name())
    }
}

impl Ord for Type {
    fn cmp(&self, other: &Self) -> Ordering {
        self.long_name().cmp(other.long_name())
    }
}

impl PartialOrd for Type {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A Typst type that is defined by a native Rust type.
pub trait NativeType {
    /// The type's name.
    ///
    /// In contrast to `data()`, this is usable in const contexts.
    const NAME: &'static str;

    /// Get the type for the native Rust type.
    fn ty() -> Type {
        Type::from(Self::data())
    }

    // Get the type data for the native Rust type.
    fn data() -> &'static NativeTypeData;
}

/// Defines a native type.
#[derive(Debug)]
pub struct NativeTypeData {
    /// The type's normal name (e.g. `str`), as exposed to Typst.
    pub name: &'static str,
    /// The type's long name (e.g. `string`), for error messages.
    pub long_name: &'static str,
    /// The type's title case name (e.g. `String`).
    pub title: &'static str,
    /// The version of Typst this type was introduced in.
    pub since: Option<Since>,
    /// The documentation for this type as a string.
    pub docs: &'static str,
    /// Where the type is defined in the source code.
    pub def_site: DefSite,
    /// A list of alternate search terms for this type.
    pub keywords: &'static [&'static str],
    /// The constructor for this type.
    pub constructor: LazyLock<Option<&'static NativeFuncData>>,
    /// Definitions in the scope of the type.
    pub scope: LazyLock<Scope>,
}

impl From<&'static NativeTypeData> for Type {
    fn from(data: &'static NativeTypeData) -> Self {
        Self(TypeInner::Native(Static(data)))
    }
}

impl From<CustomType> for Type {
    fn from(custom: CustomType) -> Self {
        Self(TypeInner::Custom(custom))
    }
}

impl From<EnumType> for Type {
    fn from(enum_: EnumType) -> Self {
        Self(TypeInner::Enum(enum_))
    }
}

cast! {
    &'static NativeTypeData,
    self => Type::from(self).into_value(),
}
