use std::fmt::{self, Display, Formatter};

use crate::{FileId, VirtualRoot};

/// The syntax a file is written in.
///
/// An edition lets the language change incompatibly without breaking existing
/// files: each file keeps the meaning of the edition it was written for.
#[derive(Debug, Default, Copy, Clone, Eq, PartialEq, Hash)]
pub enum Edition {
    /// Upstream Typst's syntax, in which the parameter `x: d` is named and has
    /// the default `d`. Files in packages use it, so that published packages
    /// keep working.
    Typst,
    /// The fork's syntax, in which `:` declares a type and `=` gives a
    /// default, as in the parameter `x: int = 1`.
    #[default]
    Fork,
}

impl Edition {
    /// Every edition, in the order they were introduced.
    pub const ALL: [Self; 2] = [Self::Typst, Self::Fork];

    /// The start of the annotation that selects an edition in the first line
    /// of a file: `// @edition typst`.
    pub const ANNOTATION: &str = "// @edition";

    /// The edition of a file with the given id and text.
    ///
    /// An annotation like `// @edition typst` in the first line decides.
    /// Without one, a file in a package uses [`Typst`](Self::Typst) and any
    /// other file, including one without an id, [`Fork`](Self::Fork).
    pub fn of(id: Option<FileId>, text: &str) -> Self {
        match Self::annotated(text) {
            Some(Ok(edition)) => edition,
            _ => match id.map(|id| id.root().clone()) {
                Some(VirtualRoot::Package(_)) => Self::Typst,
                _ => Self::Fork,
            },
        }
    }

    /// The edition that the annotation in the first line of the text names,
    /// if there is an annotation. Fails with the name if it is unknown.
    pub fn annotated(text: &str) -> Option<Result<Self, &str>> {
        let name = Self::annotation(text)?.trim();
        Some(Self::from_name(name).ok_or(name))
    }

    /// The rest of the first line after [`ANNOTATION`](Self::ANNOTATION), if
    /// the text starts with it.
    pub fn annotation(text: &str) -> Option<&str> {
        let line = text.split(['\n', '\r']).next()?;
        let rest = line.strip_prefix(Self::ANNOTATION)?;
        (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some(rest)
    }

    /// The edition with the given name, as written in an annotation.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|edition| edition.name() == name)
    }

    /// The name of the edition, as written in an annotation.
    pub fn name(self) -> &'static str {
        match self {
            Self::Typst => "typst",
            Self::Fork => "fork",
        }
    }
}

impl Display for Edition {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::PackageSpec;
    use crate::{RootedPath, VirtualPath};

    fn id(package: bool) -> FileId {
        let root = if package {
            VirtualRoot::Package("@preview/pkg:0.1.0".parse::<PackageSpec>().unwrap())
        } else {
            VirtualRoot::Project
        };
        RootedPath::new(root, VirtualPath::new("main.typ").unwrap()).intern()
    }

    #[test]
    fn test_edition_of_file() {
        assert_eq!(Edition::of(None, "#let f(x) = x"), Edition::Fork);
        assert_eq!(Edition::of(Some(id(false)), ""), Edition::Fork);
        assert_eq!(Edition::of(Some(id(true)), ""), Edition::Typst);
        assert_eq!(Edition::of(Some(id(false)), "// @edition typst\n"), Edition::Typst);
        assert_eq!(Edition::of(Some(id(true)), "// @edition fork\n"), Edition::Fork);
        assert_eq!(Edition::of(Some(id(true)), "// @edition fork  "), Edition::Fork);
        assert_eq!(Edition::of(Some(id(true)), "// @edition unknown"), Edition::Typst);
        assert_eq!(Edition::of(None, "\n// @edition typst"), Edition::Fork);
        assert_eq!(Edition::of(None, " // @edition typst"), Edition::Fork);
        assert_eq!(Edition::of(None, "// @editions typst"), Edition::Fork);
        assert_eq!(Edition::annotated("// @edition 2026"), Some(Err("2026")));
        assert_eq!(Edition::annotated("// hi"), None);
    }
}
