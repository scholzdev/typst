use typst_syntax::Spanned;

use crate::diag::{LoadError, LoadedWithin, SourceResult};
use crate::engine::Engine;
use crate::foundations::{Array, func};
use crate::loading::{DataSource, Load, rows};

/// Reads rows from an Apache Parquet file.
///
/// Returns every row of the file as an array with one dictionary per row,
/// which maps column names to values. Booleans, integers, floats and strings
/// keep their type, binary columns become bytes, dates, times and timestamps
/// become datetimes (timestamps in UTC, cut to whole seconds) and missing
/// values become `{none}`. Decimals become floats. Nested values, such as
/// lists and groups, become their text form.
///
/// This function is only available when Typst is built with the `parquet`
/// feature.
///
/// = Example <example>
/// ```example
/// #let sales = parquet("sales.parquet")
///
/// #table(
///   columns: 3,
///   [*Region*], [*Product*], [*Amount*],
///   ..sales
///     .map(s => (s.region, s.product, str(s.amount)))
///     .flatten(),
/// )
/// ```
#[func(since = "unreleased", keywords = ["arrow", "columnar"])]
pub fn parquet(
    engine: &mut Engine,
    /// A path to a Parquet file or the raw bytes of one.
    source: Spanned<DataSource>,
) -> SourceResult<Array> {
    let loaded = source.load(engine.world)?;
    let table = typst_data::parquet::read(loaded.data.clone())
        .map_err(|e| LoadError::binary("failed to read Parquet file", e))
        .within(&loaded)?;
    Ok(rows(table))
}
