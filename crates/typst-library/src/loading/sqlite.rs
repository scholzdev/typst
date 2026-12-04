use ecow::eco_vec;
use typst_data::sqlite::Error;
use typst_data::{Cell, Date, Time};
use typst_syntax::Spanned;

use crate::diag::{LoadError, LoadedWithin, SourceResult, error};
use crate::engine::Engine;
use crate::foundations::{Array, Bytes, Datetime, NoneValue, Str, cast, func};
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
    /// Values for the query's parameters, which `?` marks, in order.
    ///
    /// Passing values as parameters instead of writing them into the query
    /// spares quoting them. Booleans become `1` or `0`, and datetimes their
    /// text, like `2024-01-15` or `2024-01-15 09:30:00`, as SQLite's date
    /// functions expect.
    ///
    /// ```example
    /// #let cheap = sqlite(
    ///   "shop.sqlite",
    ///   "select name from products where price < ? order by name",
    ///   params: (6,),
    /// )
    /// #cheap.map(p => p.name).join(", ")
    /// ```
    #[named]
    #[default]
    params: Vec<Param>,
) -> SourceResult<Array> {
    let loaded = source.load(engine.world)?;
    let params: Vec<Cell> = params.into_iter().map(|p| p.0).collect();
    match typst_data::sqlite::query(loaded.data.as_slice(), &query.v, &params) {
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

/// A value for an SQL parameter.
pub struct Param(Cell);

cast! {
    Param,
    self => crate::loading::rows::value(self.0),
    _: NoneValue => Self(Cell::Null),
    v: bool => Self(Cell::Bool(v)),
    v: i64 => Self(Cell::Int(v)),
    v: f64 => Self(Cell::Float(v)),
    v: Str => Self(Cell::Str(v.into())),
    v: Bytes => Self(Cell::Bytes(v.as_slice().to_vec())),
    v: Datetime => {
        let date = match (v.year(), v.month(), v.day()) {
            (Some(year), Some(month), Some(day)) => Some(Date { year, month, day }),
            _ => None,
        };
        let time = match (v.hour(), v.minute(), v.second()) {
            (Some(hour), Some(minute), Some(second)) => Some(Time { hour, minute, second }),
            _ => None,
        };
        Self(match (date, time) {
            (Some(date), Some(time)) => Cell::Datetime(date, time),
            (Some(date), None) => Cell::Date(date),
            (None, Some(time)) => Cell::Time(time),
            (None, None) => Cell::Null,
        })
    },
}
