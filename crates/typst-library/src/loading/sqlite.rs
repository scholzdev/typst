use ecow::eco_vec;
use typst_data::sqlite::Error;
use typst_syntax::Spanned;

use crate::diag::{LoadError, LoadedWithin, SourceResult, error};
use crate::engine::Engine;
use crate::foundations::{Array, Str, func};
use crate::loading::{DataSource, Load, rows};

/// Reads rows from an SQLite database.
///
/// Runs an SQL query against the database and returns the rows it produces
/// as an array with one dictionary per row, which maps column names to
/// values. SQLite's integers, reals and text become integers, floats and
/// strings, blobs become bytes and `NULL` becomes `{none}`.
///
/// Only queries that read data run. Statements that would change the
/// database or open other files, such as `INSERT` or `ATTACH`, fail.
///
/// This function is only available when Typst is built with the `sqlite`
/// feature.
///
/// = Example <example>
/// ```example
/// #let products = sqlite(
///   "shop.sqlite",
///   "select name, price from products order by price",
/// )
///
/// #table(
///   columns: 2,
///   [*Product*], [*Price*],
///   ..products.map(p => (p.name, str(p.price))).flatten(),
/// )
/// ```
#[func(title = "SQLite", since = "unreleased", keywords = ["database", "sql"])]
pub fn sqlite(
    engine: &mut Engine,
    /// A path to an SQLite database file or the raw bytes of one.
    ///
    /// A database in write-ahead logging mode is read without its `-wal`
    /// file, so changes that SQLite has not yet written back to the database
    /// file are missing.
    source: Spanned<DataSource>,
    /// The SQL query to run.
    query: Spanned<Str>,
) -> SourceResult<Array> {
    let loaded = source.load(engine.world)?;
    match typst_data::sqlite::query(loaded.data.as_slice(), &query.v) {
        Ok(table) => Ok(rows(table)),
        Err(Error::Database(message)) => {
            Err(LoadError::binary("failed to read SQLite database", message))
                .within(&loaded)
        }
        Err(Error::Query(message)) => {
            Err(eco_vec![error!(query.span, "failed to run SQL query ({message})")])
        }
    }
}
