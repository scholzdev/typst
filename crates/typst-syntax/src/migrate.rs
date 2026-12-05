use std::fmt::{self, Display, Formatter};
use std::ops::Range;

use ecow::EcoString;

use crate::{Edition, LinkedNode, SyntaxKind, parse_edition};

/// Rewrites a file from the [`Typst`](Edition::Typst) edition to the
/// [`Fork`](Edition::Fork) edition.
///
/// Every named parameter `x: d` becomes `x = d`. An annotation like
/// `// @edition typst` is removed. With `annotate`, the result starts with
/// `// @edition fork`, which a file in a package needs because packages use
/// the `typst` edition by default.
///
/// A file without an annotation is read in the `typst` edition, so this must
/// only run on files written for it: in a file that is already in the `fork`
/// edition, the typed parameter `x: int` would become `x = int`.
pub fn migrate(text: &str, annotate: bool) -> Result<Migration, MigrateError> {
    match Edition::annotated(text) {
        Some(Ok(Edition::Fork)) => return Ok(Migration::unchanged(text)),
        Some(Err(name)) => return Err(MigrateError::UnknownEdition(name.into())),
        Some(Ok(Edition::Typst)) | None => {}
    }

    let root = parse_edition(text, Edition::Typst);
    if let Some(error) = first_error(&LinkedNode::new(&root)) {
        return Err(error);
    }

    let mut edits = vec![];
    collect_defaults(&LinkedNode::new(&root), text, &mut edits);
    let params = edits.len();

    let first_line = text.find(['\n', '\r']).unwrap_or(text.len());
    let annotation = format!("{} {}", Edition::ANNOTATION, Edition::Fork);
    if Edition::annotation(text).is_some() {
        let line = if annotate {
            0..first_line
        } else {
            0..text[first_line..]
                .strip_prefix("\r\n")
                .or_else(|| text[first_line..].strip_prefix(['\n', '\r']))
                .map_or(text.len(), |rest| text.len() - rest.len())
        };
        edits.push((line, if annotate { annotation } else { String::new() }));
    } else if annotate {
        edits.push((0..0, format!("{annotation}\n")));
    }

    edits.sort_by_key(|(range, _)| range.start);
    let mut migrated = String::with_capacity(text.len() + edits.len());
    let mut cursor = 0;
    for (range, replacement) in edits {
        migrated.push_str(&text[cursor..range.start]);
        migrated.push_str(&replacement);
        cursor = range.end;
    }
    migrated.push_str(&text[cursor..]);

    let check = parse_edition(&migrated, Edition::Fork);
    if let Some(error) = first_error(&LinkedNode::new(&check)) {
        return Err(MigrateError::Invalid(Box::new(error)));
    }

    Ok(Migration { text: migrated, params })
}

/// The result of [`migrate`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Migration {
    /// The text in the `fork` edition.
    pub text: String,
    /// How many named parameters were rewritten.
    pub params: usize,
}

impl Migration {
    fn unchanged(text: &str) -> Self {
        Self { text: text.into(), params: 0 }
    }
}

/// Why a file could not be migrated.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum MigrateError {
    /// The annotation in the first line names an unknown edition.
    UnknownEdition(EcoString),
    /// The file has a syntax error in the `typst` edition.
    Syntax { offset: usize, message: EcoString },
    /// The migrated file has a syntax error in the `fork` edition. This is a
    /// bug in the migration.
    Invalid(Box<MigrateError>),
}

impl Display for MigrateError {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match self {
            Self::UnknownEdition(name) => write!(f, "unknown edition `{name}`"),
            Self::Syntax { message, .. } => f.write_str(message),
            Self::Invalid(error) => write!(f, "the migrated file is invalid: {error}"),
        }
    }
}

/// Finds the replacements that turn each `:` of a named parameter into `=`.
fn collect_defaults(
    node: &LinkedNode,
    text: &str,
    edits: &mut Vec<(Range<usize>, String)>,
) {
    if node.kind() == SyntaxKind::Colon
        && node.parent_kind() == Some(SyntaxKind::Named)
        && node.parent().and_then(LinkedNode::parent_kind) == Some(SyntaxKind::Params)
    {
        let range = node.range();
        let spaced_before = text[..range.start].ends_with(char::is_whitespace);
        let spaced_after = text[range.end..].starts_with(char::is_whitespace);
        let eq = if spaced_after && !spaced_before { " =" } else { "=" };
        edits.push((range, eq.into()));
    }
    for child in node.children() {
        collect_defaults(&child, text, edits);
    }
}

/// The first syntax error in the tree, if any.
fn first_error(node: &LinkedNode) -> Option<MigrateError> {
    if !node.get().diagnosis().errors {
        return None;
    }
    if node.kind().is_error() {
        let message = node.get().errors_and_warnings().0.into_iter().next()?.message;
        return Some(MigrateError::Syntax { offset: node.offset(), message });
    }
    node.children().find_map(|child| first_error(&child))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn test(text: &str, annotate: bool, expected: &str, params: usize) {
        let migration = migrate(text, annotate).unwrap();
        assert_eq!(migration.text, expected);
        assert_eq!(migration.params, params);
    }

    #[test]
    fn test_migrate_params() {
        test("#let f(x, y: 1) = x", false, "#let f(x, y = 1) = x", 1);
        test("#let f(y:1, z : 2) = y", false, "#let f(y=1, z = 2) = y", 2);
        test("#((a: 1, ..b) => a)", false, "#((a = 1, ..b) => a)", 1);
        test("#let f(g: (x: 2) => x) = g", false, "#let f(g = (x = 2) => x) = g", 2);
        test("#let f(\n  a: 1,\n) = a", false, "#let f(\n  a = 1,\n) = a", 1);
    }

    #[test]
    fn test_migrate_keeps_non_params() {
        let text =
            "#let (a: b) = (a: 1)\n#f(x: 1)\n#let d = (k: 2)\n#match d { (k: v) => v }";
        test(text, false, text, 0);
    }

    #[test]
    fn test_migrate_annotation() {
        test("// @edition typst\n#let f(x: 1) = x", false, "#let f(x = 1) = x", 1);
        test("// @edition typst\r\n#let f(x: 1) = x", false, "#let f(x = 1) = x", 1);
        test("// @edition typst", false, "", 0);
        test(
            "// @edition typst\n#let f(x: 1) = x",
            true,
            "// @edition fork\n#let f(x = 1) = x",
            1,
        );
        test("#let f(x: 1) = x", true, "// @edition fork\n#let f(x = 1) = x", 1);
        test(
            "// @edition fork\n#let f(x: int) = x",
            false,
            "// @edition fork\n#let f(x: int) = x",
            0,
        );
    }

    #[test]
    fn test_migrate_errors() {
        assert_eq!(
            migrate("// @edition next\n", false),
            Err(MigrateError::UnknownEdition("next".into()))
        );
        assert!(matches!(
            migrate("#let f(x = 1) = x", false),
            Err(MigrateError::Syntax { offset: 9, .. })
        ));
    }
}
