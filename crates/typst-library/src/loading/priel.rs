use std::ops::Range;

use comemo::Tracked;
use ecow::{EcoString, EcoVec, eco_format};
use typst_data::priel::{Diagnostic, Error, run};
use typst_syntax::{DiagSpan, Span, Spanned, SubRange};

use crate::diag::{Severity, SourceDiagnostic, SourceResult, bail};
use crate::engine::Engine;
use crate::foundations::{Array, Content, IntoValue, PathOrStr, Str, cast, func};
use crate::loading::{DataSource, Load, rows};
use crate::text::RawElem;
use crate::{World, WorldExt};

/// Runs a query in the priel pipeline language.
///
/// priel is an analytical query engine with its own pipeline language. A
/// priel program loads CSV or Parquet files and transforms their rows in
/// stages such as `filter`, `select`, `derive`, `group`, `sort`, `take` and
/// `join`. This function runs such a program and returns the rows of its last
/// query as an array with one dictionary per row, which maps column names to
/// values, ready for a [table].
///
/// Paths in `load` statements are resolved like paths given to [`csv`]: if
/// they start with a slash, relative to the project root, and else relative
/// to the file that calls this function. priel guesses the delimiter, the
/// header and the type of each column of a CSV file: integers, floats,
/// booleans, dates and strings become integers, floats, booleans, datetimes
/// and strings, and empty fields become `{none}`. `save` and `explain`
/// statements are not available.
///
/// When two columns of a join have the same name, their keys are qualified
/// with the name of their table, like `orders.id`.
///
/// This function is only available when Typst is built with the `priel`
/// feature and with priel itself, which is not published. See
/// `crates/typst-data/README.md` in Typst's repository.
///
/// = Example <example>
/// ````typ
/// #let regions = priel(```
///   load "sales.csv"
///   filter amount > 100
///   group region (total = sum(amount), sales = count())
///   sort -total
/// ```)
///
/// #table(
///   columns: 3,
///   [*Region*], [*Total*], [*Sales*],
///   ..regions
///     .map(r => (r.region, str(r.total), str(r.sales)))
///     .flatten(),
/// )
/// ````
#[func(since = "unreleased", keywords = ["query", "pipeline", "group", "aggregate"])]
pub fn priel(
    engine: &mut Engine,
    /// The priel program, as a string or a raw block.
    ///
    /// A raw block needs no escaped quotes around paths and keeps one stage
    /// per line readable.
    program: Spanned<Program>,
) -> SourceResult<Array> {
    let Spanned { v: Program(src), span } = program;
    let world = engine.world;
    let output = run(&src, |path| {
        let source = DataSource::Path(PathOrStr::Str(path.into()));
        Spanned::new(source, span).load(world).map(|loaded| loaded.data)
    })
    .map_err(|error| match error {
        Error::Program(diagnostics) => diagnostics
            .iter()
            .map(|d| convert(Severity::Error, world, span, &src, d))
            .collect::<EcoVec<_>>(),
        Error::Read { span: range, error } => {
            let at = locate(world, span, &src, range).unwrap_or(span.into());
            error
                .into_iter()
                .map(|d| SourceDiagnostic { span: at, ..d })
                .collect()
        }
    })?;
    for warning in &output.warnings {
        engine
            .sink
            .warn(convert(Severity::Warning, world, span, &src, warning));
    }
    Ok(rows(output.table))
}

/// The text of a priel program.
pub struct Program(EcoString);

cast! {
    Program,
    v: Str => Self(v.into()),
    v: Content => match v.to_packed::<RawElem>() {
        Some(raw) => Self(raw.text.clone().into_value().cast::<Str>()?.into()),
        None => bail!("expected string or raw block, found content"),
    },
}

/// Turns a priel diagnostic about `src`, the program given at `span`, into a
/// Typst one.
fn convert(
    severity: Severity,
    world: Tracked<dyn World + '_>,
    span: Span,
    src: &str,
    diagnostic: &Diagnostic,
) -> SourceDiagnostic {
    let at = locate(world, span, src, diagnostic.span.clone());
    let mut converted =
        SourceDiagnostic::error(at.unwrap_or(span.into()), &diagnostic.message);
    converted.severity = severity;
    if at.is_none() {
        let before = &src[..diagnostic.span.start.min(src.len())];
        let line = before.matches('\n').count() + 1;
        let column = before.chars().rev().take_while(|&c| c != '\n').count() + 1;
        converted.hint(eco_format!(
            "{} (in line {line}, column {column} of the program)",
            diagnostic.label
        ));
    }
    if let Some(help) = &diagnostic.help {
        converted.hint(help.as_str());
    }
    converted
}

/// The span of `range` in the program, if the program appears verbatim in
/// the source of its argument: a string without escapes, or a raw block
/// without indentation.
fn locate(
    world: Tracked<dyn World + '_>,
    span: Span,
    src: &str,
    range: Range<usize>,
) -> Option<DiagSpan> {
    let source = world.source(span.id()?).ok()?;
    let offset = source.text().get(world.range(span)?)?.find(src)?;
    let sub_range = SubRange::new(offset + range.start, offset + range.end)?;
    Some(DiagSpan::from_span(span, Some(sub_range)))
}
