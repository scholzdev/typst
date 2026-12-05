use std::fmt::{self, Display, Formatter};
use std::ops::Range;

use ecow::EcoString;

use crate::{Edition, LinkedNode, SyntaxKind, ast, parse_edition};

/// Rewrites a file from the [`Typst`](Edition::Typst) edition to the
/// [`Fork`](Edition::Fork) edition.
///
/// Every named parameter `x: d` becomes `x = d`. An annotation like
/// `// @edition typst` is removed. With `annotate`, the result starts with
/// `// @edition fork`, which a file in a package needs because packages use
/// the `typst` edition by default.
///
/// In both editions, the old declarations `let type p(..) = { .. }` and
/// `let enum e(..) = { .. }` lose their `let` and `=`, and the old lint
/// comments `// lint-allow: <ids>` become `// @allow <ids>`. A file annotated
/// with `// @edition fork` only gets these rewrites.
///
/// A file without an annotation is read in the `typst` edition, unless it is
/// already written for the `fork` edition: it only parses in the `fork`
/// edition, or it has a parameter with a type and a default, `x: T = d`,
/// which the `typst` edition reads as an assignment in a default. So
/// migrating a migrated file changes nothing. A file in the `fork` edition
/// whose only parameters with a colon are typed, like `x: int`, cannot be
/// told apart from one in the `typst` edition, and `x: int` would become
/// `x = int`; annotate such a file.
pub fn migrate(text: &str, annotate: bool) -> Result<Migration, MigrateError> {
    let annotated = match Edition::annotated(text) {
        Some(Ok(edition)) => Some(edition),
        Some(Err(name)) => return Err(MigrateError::UnknownEdition(name.into())),
        None => None,
    };

    let mut edits = vec![];
    let root = parse_edition(text, annotated.unwrap_or(Edition::Typst));
    let declarations = collect_declarations(&LinkedNode::new(&root), text, &mut edits);
    let allows = collect_allows(&LinkedNode::new(&root), text, &mut edits);
    let text = &apply(text, edits);
    let fork = match annotated {
        Some(edition) => edition == Edition::Fork,
        None => is_fork(text),
    };
    let annotation = format!("{} {}", Edition::ANNOTATION, Edition::Fork);
    if fork {
        let root = parse_edition(text, Edition::Fork);
        if let Some(error) = first_error(&LinkedNode::new(&root)) {
            return Err(error);
        }
        let text = match annotated {
            None if annotate => format!("{annotation}\n{text}"),
            _ => text.clone(),
        };
        return Ok(Migration { text, params: 0, declarations, allows });
    }

    let root = parse_edition(text, Edition::Typst);
    if let Some(error) = first_error(&LinkedNode::new(&root)) {
        return Err(error);
    }

    let mut edits = vec![];
    collect_defaults(&LinkedNode::new(&root), text, &mut edits);
    let params = edits.len();

    let first_line = text.find(['\n', '\r']).unwrap_or(text.len());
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

    let migrated = apply(text, edits);
    let check = parse_edition(&migrated, Edition::Fork);
    if let Some(error) = first_error(&LinkedNode::new(&check)) {
        return Err(MigrateError::Invalid(Box::new(error)));
    }

    Ok(Migration { text: migrated, params, declarations, allows })
}

/// Whether a file without an edition annotation is already written for the
/// `fork` edition.
fn is_fork(text: &str) -> bool {
    let fork = parse_edition(text, Edition::Fork);
    if first_error(&LinkedNode::new(&fork)).is_some() {
        return false;
    }
    let typst = parse_edition(text, Edition::Typst);
    let typst = LinkedNode::new(&typst);
    first_error(&typst).is_some() || has_typed_default(&typst)
}

/// Whether a parameter in the `typst` edition has an assignment as its
/// default, as `x: T = d` from the `fork` edition reads.
fn has_typed_default(node: &LinkedNode) -> bool {
    if node.kind() == SyntaxKind::Named
        && node.parent_kind() == Some(SyntaxKind::Params)
        && node.cast::<ast::Named>().is_some_and(|named| {
            matches!(named.expr(), ast::Expr::Binary(binary) if binary.op() == ast::BinOp::Assign)
        })
    {
        return true;
    }
    node.children().any(|child| has_typed_default(&child))
}

/// Applies non-overlapping replacements to a text.
fn apply(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| range.start);
    let mut result = String::with_capacity(text.len());
    let mut cursor = 0;
    for (range, replacement) in edits {
        result.push_str(&text[cursor..range.start]);
        result.push_str(&replacement);
        cursor = range.end;
    }
    result.push_str(&text[cursor..]);
    result
}

/// The result of [`migrate`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Migration {
    /// The text in the `fork` edition.
    pub text: String,
    /// How many named parameters were rewritten.
    pub params: usize,
    /// How many `let type` and `let enum` declarations were rewritten.
    pub declarations: usize,
    /// How many `// lint-allow:` comments became `// @allow`.
    pub allows: usize,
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

/// Finds the removals of `let` and `=` in old `let type` and `let enum`
/// declarations, which the parser keeps as errors. Returns how many
/// declarations had a `let`.
fn collect_declarations(
    node: &LinkedNode,
    text: &str,
    edits: &mut Vec<(Range<usize>, String)>,
) -> usize {
    let mut count = 0;
    if node.kind().is_error()
        && matches!(node.parent_kind(), Some(SyntaxKind::TypeDef | SyntaxKind::EnumDef))
    {
        let range = node.range();
        match &text[range.clone()] {
            "let" => {
                let spaces = text[range.end..].len()
                    - text[range.end..].trim_start_matches([' ', '\t']).len();
                edits.push((range.start..range.end + spaces, String::new()));
                count += 1;
            }
            "=" => {
                let spaces = text[..range.start].len()
                    - text[..range.start].trim_end_matches([' ', '\t']).len();
                edits.push((range.start - spaces..range.end, String::new()));
            }
            _ => {}
        }
    }
    for child in node.children() {
        count += collect_declarations(&child, text, edits);
    }
    count
}

/// Finds the replacements that turn each `// lint-allow: <ids>` comment into
/// `// @allow <ids>`. Returns how many comments it found.
fn collect_allows(
    node: &LinkedNode,
    text: &str,
    edits: &mut Vec<(Range<usize>, String)>,
) -> usize {
    const OLD: &str = "lint-allow:";
    if node.kind() == SyntaxKind::LineComment {
        let range = node.range();
        let comment = &text[range.clone()];
        let rest = comment.strip_prefix("//").unwrap_or(comment).trim_start();
        if let Some(ids) = rest.strip_prefix(OLD) {
            let start = range.end - rest.len();
            let spaced = ids.starts_with(char::is_whitespace);
            let annotation = if spaced { "@allow" } else { "@allow " };
            edits.push((start..start + OLD.len(), annotation.into()));
            return 1;
        }
    }
    node.children().map(|child| collect_allows(&child, text, edits)).sum()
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
    fn test_migrate_declarations() {
        let migrate = |text| migrate(text, false).unwrap();
        let migration = migrate("#let type p(x: 1) = { let f() = 1 }\n#p()");
        assert_eq!(migration.text, "#type p(x = 1) { let f() = 1 }\n#p()");
        assert_eq!((migration.params, migration.declarations), (1, 1));
        let migration = migrate("#let enum e(a, b(y: 2))\n#private let type q()={}");
        assert_eq!(migration.text, "#enum e(a, b(y = 2))\n#private type q(){}");
        assert_eq!((migration.params, migration.declarations), (1, 2));
        let migration = migrate("// @edition fork\n#let type p(x: int) = {}");
        assert_eq!(migration.text, "// @edition fork\n#type p(x: int) {}");
        assert_eq!((migration.params, migration.declarations), (0, 1));
    }

    #[test]
    fn test_migrate_allows() {
        let migrate = |text| migrate(text, false).unwrap();
        let migration = migrate("// lint-allow: if-set\n#if a { set text(red) }");
        assert_eq!(migration.text, "// @allow if-set\n#if a { set text(red) }");
        assert_eq!(migration.allows, 1);
        let migration = migrate("#let x = 1 //lint-allow:unused-binding, if-set");
        assert_eq!(migration.text, "#let x = 1 //@allow unused-binding, if-set");
        let migration =
            migrate("// @edition fork\n// lint-allow: if-set\n// lint-allowed");
        assert_eq!(migration.text, "// @edition fork\n// @allow if-set\n// lint-allowed");
        assert_eq!(migration.allows, 1);
        assert_eq!(migrate("/* lint-allow: if-set */").allows, 0);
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
            migrate("#let f(x: 1) = (x", false),
            Err(MigrateError::Syntax { offset: 15, .. })
        ));
    }

    #[test]
    fn test_migrate_already_fork() {
        // Only parses in the `fork` edition.
        test("#let f(x = 1) = x", false, "#let f(x = 1) = x", 0);
        // A type and a default, which reads as an assignment in a default in
        // the `typst` edition.
        let text = "#let hint(fill: color = yellow, body) = body";
        test(text, false, text, 0);
        // A package needs the annotation to read the file as `fork`.
        test("#let f(x = 1) = x", true, "// @edition fork\n#let f(x = 1) = x", 0);
        // Declarations and lint comments are still rewritten.
        let migration =
            migrate("#let type p(x = 1) = {}\n// lint-allow: if-set", false).unwrap();
        assert_eq!(migration.text, "#type p(x = 1) {}\n// @allow if-set");
        assert_eq!(migration.params, 0);
    }

    #[test]
    fn test_migrate_idempotent() {
        for text in [
            "#let f(x, y: 1) = x",
            "#let f(x: 1, y: (a: 2)) = x\n#let type p(z: 3) = {}",
            "#let f(x: 1) = x\n#let g(y: int = 2) = y",
            "#let f(x) = x",
        ] {
            for annotate in [false, true] {
                let once = migrate(text, annotate).unwrap().text;
                let twice = migrate(&once, annotate).unwrap();
                assert_eq!(twice.text, once, "{text:?}");
                assert_eq!(twice.params, 0, "{text:?}");
            }
        }
    }
}
