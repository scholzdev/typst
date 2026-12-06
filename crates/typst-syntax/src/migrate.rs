use std::fmt::{self, Display, Formatter};
use std::ops::Range;

use ecow::{EcoString, eco_format};

use crate::{Edition, LinkedNode, SyntaxKind, SyntaxMode, ast, parse_edition};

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
/// migrating a migrated file changes nothing.
///
/// A parameter `x: T` whose default is statically a type, like `int | none`,
/// is read as a typed parameter of the `fork` edition and left alone, with a
/// note in [`Migration::notes`]. So a file in the `fork` edition whose only
/// parameters with a colon are typed stays the same.
pub fn migrate(text: &str, annotate: bool) -> Result<Migration, MigrateError> {
    let annotated = match Edition::annotated(text) {
        Some(Ok(edition)) => Some(edition),
        Some(Err(name)) => return Err(MigrateError::UnknownEdition(name.into())),
        None => None,
    };

    let mut edits = vec![];
    let root = parse_edition(text, annotated.unwrap_or(Edition::Typst));
    let root = LinkedNode::new(&root);
    let declarations = collect_declarations(&root, text, &mut edits);
    let allows = collect_allows(&root, text, &mut edits);
    let renamed = apply(text, edits.clone());
    let fork = match annotated {
        Some(edition) => edition == Edition::Fork,
        None => is_fork(&renamed),
    };
    let annotation = format!("{} {}", Edition::ANNOTATION, Edition::Fork);
    if fork {
        let check = parse_edition(&renamed, Edition::Fork);
        if let Some(error) = first_error(&LinkedNode::new(&check)) {
            return Err(error);
        }
        let text = match annotated {
            None if annotate => format!("{annotation}\n{renamed}"),
            _ => renamed,
        };
        return Ok(Migration {
            text,
            params: 0,
            declarations,
            allows,
            notes: vec![],
            warnings: vec![],
        });
    }

    let check = parse_edition(&renamed, Edition::Typst);
    if let Some(error) = first_error(&LinkedNode::new(&check)) {
        return Err(error);
    }

    // The parameters are the same in the original and the renamed text, but
    // the notes need offsets into the original.
    let mut types = vec![];
    collect_types(&root, &mut types);
    let mut notes = vec![];
    collect_strings(&root, text, &mut edits);
    let before = edits.len();
    collect_defaults(&root, text, &types, &mut edits, &mut notes);
    let params = edits.len() - before;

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

    let migrated = apply(text, edits.clone());
    let check = parse_edition(&migrated, Edition::Fork);
    if let Some(mut error) = first_error(&LinkedNode::new(&check)) {
        // Report the position in the original text.
        if let MigrateError::Syntax { offset, .. } = &mut error {
            *offset = original_offset(&edits, *offset);
        }
        return Err(MigrateError::Invalid(Box::new(error)));
    }
    let mut warnings = vec![];
    meaning_changes(
        &root,
        &LinkedNode::new(&check),
        &migrated,
        &mut warnings,
        &mut notes,
    );

    Ok(Migration {
        text: migrated,
        params,
        declarations,
        allows,
        notes,
        warnings,
    })
}

/// Maps an offset in the text after `edits` to the original text.
fn original_offset(edits: &[(Range<usize>, String)], offset: usize) -> usize {
    let mut edits = edits.to_vec();
    edits.sort_by_key(|(range, _)| range.start);
    let mut shift = 0_isize;
    for (range, replacement) in edits {
        let start = (range.start as isize + shift) as usize;
        if offset < start {
            break;
        }
        if offset < start + replacement.len() {
            return range.start;
        }
        shift += replacement.len() as isize - range.len() as isize;
    }
    (offset as isize - shift) as usize
}

/// Finds meaning changes that the rewrite cannot fix: equations whose
/// attachments parse differently in the `fork` edition, and the `math.var`
/// wrapping of letters. Math is not rewritten, so the equations of both trees
/// match in order.
fn meaning_changes(
    typst: &LinkedNode,
    fork: &LinkedNode,
    migrated: &str,
    warnings: &mut Vec<MigrateNote>,
    notes: &mut Vec<MigrateNote>,
) {
    let (mut old, mut new) = (vec![], vec![]);
    collect_equations(typst, &mut old);
    collect_equations(fork, &mut new);
    let Some(first) = old.first() else { return };

    let hint = Some(
        "write explicit parentheses to keep the old meaning, like `f_(i(x))`".into(),
    );
    let warn = |offset, message: &str| MigrateNote {
        offset,
        message: message.into(),
        hint: hint.clone(),
    };
    if old.len() != new.len() {
        warnings.push(warn(
            0,
            "attachments in this file may bind differently in the fork edition",
        ));
    } else {
        for (a, b) in old.iter().zip(&new) {
            if shape(a) != shape(b) {
                warnings.push(warn(
                    a.offset(),
                    "attachments in this equation bind differently in the fork edition",
                ));
            }
        }
    }

    // Shortcut: a text search, which may also match unrelated code.
    const INSPECT: [&str; 5] = [".func()", ".fields()", ".body", "repr(", "math."];
    if INSPECT.iter().any(|needle| migrated.contains(needle)) {
        notes.push(MigrateNote {
            offset: first.offset(),
            message: "the fork edition wraps single letters in math in `math.var`; \
                      code that inspects math content may need updating"
                .into(),
            hint: None,
        });
    }
}

fn collect_equations<'a>(node: &LinkedNode<'a>, out: &mut Vec<LinkedNode<'a>>) {
    if node.kind() == SyntaxKind::Equation {
        out.push(node.clone());
    }
    for child in node.children() {
        collect_equations(&child, out);
    }
}

/// The kinds of a node and its descendants.
fn shape(node: &LinkedNode) -> String {
    let mut out = format!("{:?}(", node.kind());
    for child in node.children() {
        out.push_str(&shape(&child));
    }
    out.push(')');
    out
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
    /// The parameters that were left alone because their default is a type.
    pub notes: Vec<MigrateNote>,
    /// Meaning changes in the `fork` edition that were not rewritten.
    pub warnings: Vec<MigrateNote>,
}

/// A note or warning about the original text. For a note, it is a parameter that [`migrate`] left alone, because `x: T` reads as a typed
/// parameter of the `fork` edition. In the `typst` edition, it would be a
/// named parameter with a type as its default.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MigrateNote {
    /// Where the parameter starts in the original text.
    pub offset: usize,
    /// What was left alone and how to rewrite it if it is a default.
    pub message: EcoString,
    /// How to keep the old meaning, if there is a way.
    pub hint: Option<EcoString>,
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

/// Finds the replacements that turn each `:` of a named parameter into `=`,
/// and a note for each parameter whose default is a type, which keeps its `:`.
fn collect_defaults(
    node: &LinkedNode,
    text: &str,
    types: &[&str],
    edits: &mut Vec<(Range<usize>, String)>,
    notes: &mut Vec<MigrateNote>,
) {
    if node.parent_kind() == Some(SyntaxKind::Params)
        && let Some(named) = node.cast::<ast::Named>()
        && let Some(colon) =
            node.children().find(|child| child.kind() == SyntaxKind::Colon)
    {
        if is_type(named.expr(), types) {
            let source = |range: Range<usize>| {
                text[range].split_whitespace().collect::<Vec<_>>().join(" ")
            };
            let message = eco_format!(
                "`{}` reads as a type, so it was left as a typed parameter; \
                 write `{} = {}` if it is a default",
                source(node.range()),
                named.name().as_str(),
                source(colon.range().end..node.range().end),
            );
            notes.push(MigrateNote { offset: node.offset(), message, hint: None });
        } else {
            let range = colon.range();
            let spaced_before = text[..range.start].ends_with(char::is_whitespace);
            let spaced_after = text[range.end..].starts_with(char::is_whitespace);
            let eq = if spaced_after && !spaced_before { " =" } else { "=" };
            edits.push((range, eq.into()));
        }
    }
    for child in node.children() {
        collect_defaults(&child, text, types, edits, notes);
    }
}

/// The types that every file can name: those in the global scope of the
/// standard library.
const BUILTIN_TYPES: &[&str] = &[
    "alignment",
    "angle",
    "arguments",
    "array",
    "bool",
    "bytes",
    "color",
    "content",
    "counter",
    "datetime",
    "decimal",
    "dictionary",
    "direction",
    "duration",
    "float",
    "fraction",
    "function",
    "gradient",
    "int",
    "label",
    "length",
    "location",
    "module",
    "path",
    "ratio",
    "regex",
    "relative",
    "selector",
    "state",
    "str",
    "stroke",
    "symbol",
    "tiling",
    "type",
    "version",
];

/// Finds the names of the `type` and `enum` declarations in a file.
fn collect_types<'a>(node: &LinkedNode<'a>, types: &mut Vec<&'a str>) {
    if let Some(def) = node.get().cast::<ast::TypeDef>() {
        types.push(def.name().as_str());
    } else if let Some(def) = node.get().cast::<ast::EnumDef>() {
        types.push(def.name().as_str());
    }
    for child in node.children() {
        collect_types(&child, types);
    }
}

/// Whether a parameter's default is statically a type, so that `x: T` is a
/// typed parameter of the `fork` edition rather than a default.
///
/// That holds for the name of a builtin type or of a `type` or `enum` in the
/// file, and for a union with `|` in which one alternative is such a name or a
/// literal, like `int | none` or `"a" | "b"`, and the others are names or
/// paths, like `punkt | none` for an imported type. A union with a literal or a
/// type in it is a pattern, because only element functions, labels, and
/// selectors join into a selector. A literal or an unknown name on its own is
/// a default. An optional type `T?` and a function type `A -> B` do not parse
/// in the `typst` edition, so a file with one counts as a `fork` file.
fn is_type(expr: ast::Expr, types: &[&str]) -> bool {
    let named = |expr: ast::Expr| match expr {
        ast::Expr::Ident(ident) => {
            BUILTIN_TYPES.contains(&ident.as_str()) || types.contains(&ident.as_str())
        }
        _ => false,
    };
    let mut alternatives = vec![];
    union_alternatives(expr, &mut alternatives);
    match alternatives.as_slice() {
        [single] => named(*single),
        _ => {
            alternatives.iter().any(|alt| named(*alt) || alt.is_literal())
                && alternatives.iter().all(|alt| {
                    alt.is_literal()
                        || matches!(alt, ast::Expr::Ident(_) | ast::Expr::FieldAccess(_))
                })
        }
    }
}

/// The alternatives of a union, like `int`, `str`, and `none` in
/// `(int | str) | none`, or the expression itself if it is no union.
fn union_alternatives<'a>(expr: ast::Expr<'a>, alternatives: &mut Vec<ast::Expr<'a>>) {
    match expr {
        ast::Expr::Parenthesized(paren) => union_alternatives(paren.expr(), alternatives),
        ast::Expr::Binary(binary) if binary.op() == ast::BinOp::Union => {
            union_alternatives(binary.lhs(), alternatives);
            union_alternatives(binary.rhs(), alternatives);
        }
        expr => alternatives.push(expr),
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

/// Finds the strings in code with a `\(`, which starts an interpolation in the
/// `fork` edition, and escapes its backslash to keep the text.
fn collect_strings(
    node: &LinkedNode,
    text: &str,
    edits: &mut Vec<(Range<usize>, String)>,
) {
    if node.kind() == SyntaxKind::Str && node.mode_after() == Some(SyntaxMode::Code) {
        let range = node.range();
        let mut chars = text[range.clone()].char_indices();
        while let Some((i, c)) = chars.next() {
            if c != '\\' {
                continue;
            }
            if let Some((_, '(')) = chars.next() {
                let start = range.start + i;
                edits.push((start..start + 2, "\\\\(".into()));
            }
        }
    }
    for child in node.children() {
        collect_strings(&child, text, edits);
    }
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
        let error = node.get().errors_and_warnings().0.into_iter().next()?;
        let mut message = error.message;
        if let Some(hint) = error.hints.first() {
            message = eco_format!("{message}; {}", hint.v);
        }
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
        let migration = migrate("#let record r(x: 1) = {}\n#let f(y: r) = y");
        assert_eq!(migration.text, "#record r(x = 1) {}\n#let f(y: r) = y");
        assert_eq!((migration.params, migration.declarations), (1, 1));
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
    fn test_migrate_warnings() {
        let warnings = |text| migrate(text, false).unwrap().warnings;
        assert_eq!(warnings("$x^2 + f(x)$").len(), 0);
        assert_eq!(warnings("$x^2 + f(x)$ $f_i(x)$ $f'(x)$ $a_b$").len(), 2);
        assert_eq!(warnings("a $f_i(x)$")[0].offset, 2);
        assert!(warnings("a $f_i(x)$")[0].hint.is_some());
        let notes = |text| migrate(text, false).unwrap().notes;
        assert_eq!(notes("$x$ #repr(1)").len(), 1);
        assert_eq!(notes("$x$").len(), 0);
        assert_eq!(notes("#repr(1)").len(), 0);
    }

    #[test]
    fn test_migrate_keyword_hint() {
        let Err(MigrateError::Invalid(error)) = migrate("// hi\n#let match = 1", false)
        else {
            panic!("expected an error");
        };
        let MigrateError::Syntax { offset, message } = *error else { panic!() };
        assert_eq!(offset, 11);
        assert!(message.contains("try `match_` instead"), "{message}");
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
    fn test_migrate_keeps_typed_params() {
        let notes = |text| migrate(text, false).unwrap().notes;
        for text in [
            "#type punkt(x: int | float, y: int | float) {\n  let o = punkt(0, 0)\n}",
            "#let f(x: int, fill: color, body: content) = x",
            "#let f(x: (int | float)) = x",
            "#enum art(info, warning)\n#let f(kind: art) = kind",
            "#type p(x: int)\n#let f(q: p | none) = q",
            "#let f(side: \"left\" | \"right\") = side",
            "#let f(x: lib.punkt | none, y: 1 | 2) = x",
        ] {
            test(text, false, text, 0);
            assert!(!notes(text).is_empty(), "{text:?}");
        }
        assert_eq!(
            notes("#let f(x: int |\n  float) = x"),
            [MigrateNote {
                offset: 7,
                message: "`x: int | float` reads as a type, so it was left as a \
                          typed parameter; write `x = int | float` if it is a default"
                    .into(),
                hint: None,
            }]
        );
    }

    #[test]
    fn test_migrate_rewrites_value_defaults() {
        for (text, expected) in [
            ("#let f(side: \"left\") = side", "#let f(side = \"left\") = side"),
            ("#let f(x: none, y: auto) = x", "#let f(x = none, y = auto) = x"),
            ("#let f(x: punkt) = x", "#let f(x = punkt) = x"),
            ("#let f(t: heading | figure) = t", "#let f(t = heading | figure) = t"),
            ("#let f(t: <a> | none) = t", "#let f(t = <a> | none) = t"),
            ("#let f(n: int(\"1\")) = n", "#let f(n = int(\"1\")) = n"),
        ] {
            let migration = migrate(text, false).unwrap();
            assert_eq!(migration.text, expected);
            assert_eq!(migration.notes, []);
        }
    }

    #[test]
    fn test_migrate_mixed_params() {
        let text = "#let type p(x: 1, y: int) = {}\n#let f(z: str, w: (a: 1)) = z";
        let migration = migrate(text, false).unwrap();
        assert_eq!(
            migration.text,
            "#type p(x = 1, y: int) {}\n#let f(z: str, w = (a: 1)) = z"
        );
        assert_eq!((migration.params, migration.declarations), (2, 1));
        let offsets: Vec<_> = migration.notes.iter().map(|note| note.offset).collect();
        assert_eq!(offsets, [text.find("y: int").unwrap(), text.find("z: str").unwrap()]);
    }

    #[test]
    fn test_migrate_fork_only_types() {
        // An optional or function type does not parse in the `typst` edition.
        for text in ["#let f(x: int?) = x", "#let f(g: int -> bool) = g"] {
            let migration = migrate(text, false).unwrap();
            assert_eq!(migration.text, text);
            assert_eq!(migration.notes, []);
        }
    }

    #[test]
    fn test_migrate_escapes_interpolation() {
        let text = "#let s = \"a \\(b) \\\\(c) \\n\\(d)\"\n$\"x\\(y)\"$ #\"z\\(w)\"";
        let migrated = migrate(text, false).unwrap().text;
        assert_eq!(
            migrated,
            "#let s = \"a \\\\(b) \\\\(c) \\n\\\\(d)\"\n$\"x\\(y)\"$ #\"z\\\\(w)\""
        );
        assert_eq!(migrate(&migrated, false).unwrap().text, migrated);
        // The meaning stays the same.
        let old = parse_edition(text, Edition::Typst);
        let new = parse_edition(&migrated, Edition::Fork);
        assert!(first_error(&LinkedNode::new(&new)).is_none());
        assert!(!format!("{new:?}").contains("InterpolatedStr"));
        assert!(format!("{old:?}").contains("Str"));
    }

    #[test]
    fn test_migrate_idempotent() {
        for text in [
            "#let f(x, y: 1) = x",
            "#let f(x: 1, y: (a: 2)) = x\n#let type p(z: 3) = {}",
            "#let f(x: 1) = x\n#let g(y: int = 2) = y",
            "#let f(x) = x",
            "#let f(x: int, y: 1) = x",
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
