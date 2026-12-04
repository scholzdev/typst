//! Queries against an SQLite database held in memory.

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, ErrorCode, MAIN_DB, params_from_iter};

use crate::{Cell, Table};

/// Runs the SQL statement `sql` against the database file `database` and
/// returns the rows it produces. `params` fill the statement's parameters
/// (`?`, `?2`, ...) in order.
///
/// Only reading statements run. Anything else, including `ATTACH`, which
/// would open other files, fails.
pub fn query(database: &[u8], sql: &str, params: &[Cell]) -> Result<Table, Error> {
    let mut bytes = database.to_vec();
    // A database in WAL mode marks it in the read and write versions at
    // bytes 18 and 19. Without the WAL file next to it, SQLite cannot open
    // such a file from memory; as version 1 it reads the same pages.
    if bytes.len() >= 100 && bytes[18] == 2 && bytes[19] == 2 {
        bytes[18] = 1;
        bytes[19] = 1;
    }
    let mut connection = Connection::open_in_memory().map_err(Error::from)?;
    connection
        .deserialize_read_exact(MAIN_DB, bytes.as_slice(), bytes.len(), true)
        .map_err(|e| Error::Database(e.to_string()))?;
    connection.authorizer(Some(only_reads)).map_err(Error::from)?;

    let mut statement = connection.prepare(sql).map_err(Error::from)?;
    let columns: Vec<String> = statement.column_names().map(String::from).collect();
    let width = columns.len();
    let mut rows = Vec::new();
    let params = params_from_iter(params.iter().map(parameter));
    let mut cursor = statement.query(params).map_err(Error::from)?;
    while let Some(row) = cursor.next().map_err(Error::from)? {
        let mut cells = Vec::with_capacity(width);
        for i in 0..width {
            let value = row.get_ref(i).map_err(Error::from)?;
            cells.push(match value {
                ValueRef::Null => Cell::Null,
                ValueRef::Integer(v) => Cell::Int(v),
                ValueRef::Real(v) => Cell::Float(v),
                ValueRef::Text(v) => Cell::Str(String::from_utf8_lossy(v).into_owned()),
                ValueRef::Blob(v) => Cell::Bytes(v.to_vec()),
            });
        }
        rows.push(cells);
    }
    Ok(Table { columns, rows })
}

/// A cell as an SQL value. SQLite has no booleans and no dates: booleans
/// become 0 or 1, dates and times their ISO 8601 text, as SQLite's date
/// functions expect.
fn parameter(cell: &Cell) -> Value {
    match cell {
        Cell::Null => Value::Null,
        Cell::Bool(v) => Value::Integer((*v).into()),
        Cell::Int(v) => Value::Integer(*v),
        Cell::Float(v) => Value::Real(*v),
        Cell::Str(v) => Value::Text(v.clone()),
        Cell::Bytes(v) => Value::Blob(v.clone()),
        Cell::Date(date) => Value::Text(date.to_string()),
        Cell::Time(time) => Value::Text(time.to_string()),
        Cell::Datetime(date, time) => Value::Text(format!("{date} {time}")),
    }
}

/// Why a query failed.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The bytes are no SQLite database.
    Database(String),
    /// The database is fine, but the query is not.
    Query(String),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => {
                Self::Database(error.to_string())
            }
            _ => Self::Query(error.to_string()),
        }
    }
}

fn only_reads(context: AuthContext<'_>) -> Authorization {
    match context.action {
        AuthAction::Select
        | AuthAction::Read { .. }
        | AuthAction::Function { .. }
        | AuthAction::Recursive => Authorization::Allow,
        _ => Authorization::Deny,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database(sql: &str) -> Vec<u8> {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(sql).unwrap();
        connection.serialize(MAIN_DB).unwrap().to_vec()
    }

    #[test]
    fn reads_every_storage_class() {
        let db = database(
            "create table t (a, b, c, d, e);
             insert into t values (1, 2.5, 'x', x'00ff', null);",
        );
        let table = query(&db, "select * from t", &[]).unwrap();
        assert_eq!(table.columns, ["a", "b", "c", "d", "e"]);
        assert_eq!(
            table.rows,
            [[
                Cell::Int(1),
                Cell::Float(2.5),
                Cell::Str("x".into()),
                Cell::Bytes(vec![0, 255]),
                Cell::Null,
            ]]
        );
    }

    #[test]
    fn reads_databases_in_wal_mode() {
        let db = include_bytes!("../../../tests/data/shop.sqlite");
        assert_eq!(db[18..20], [2, 2]);
        let table = query(db, "select name from products order by id", &[]).unwrap();
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0], [Cell::Str("Tea".into())]);
    }

    #[test]
    fn runs_joins_aggregates_and_recursive_queries() {
        let db = database(
            "create table t (k, v);
             insert into t values ('a', 1), ('a', 2), ('b', 5);",
        );
        let table =
            query(&db, "select k, sum(v) as s from t group by k order by s desc", &[])
                .unwrap();
        assert_eq!(table.columns, ["k", "s"]);
        assert_eq!(table.rows[0], [Cell::Str("b".into()), Cell::Int(5)]);
        let table = query(
            &db,
            "with recursive n(i) as (select 1 union all select i + 1 from n where i < 3)
             select count(*) from n",
            &[],
        )
        .unwrap();
        assert_eq!(table.rows, [[Cell::Int(3)]]);
    }

    #[test]
    fn binds_parameters() {
        let db =
            database("create table t (k, v); insert into t values ('a', 1), ('b', 2);");
        let sql = "select ?2 as d, k from t where v > ?1";
        let date = Cell::Date(crate::Date { year: 2024, month: 1, day: 5 });
        let table = query(&db, sql, &[Cell::Float(1.5), date]).unwrap();
        assert_eq!(table.rows, [[Cell::Str("2024-01-05".into()), Cell::Str("b".into())]]);
        let Err(Error::Query(error)) = query(&db, sql, &[]) else { panic!() };
        assert!(error.contains("parameters"), "{error}");
    }

    #[test]
    fn refuses_everything_but_reads() {
        let db = database("create table t (a);");
        for sql in [
            "insert into t values (1)",
            "create table u (b)",
            "attach database 'other.db' as other",
            "vacuum into 'copy.db'",
            "pragma journal_mode = delete",
        ] {
            let Err(Error::Query(error)) = query(&db, sql, &[]) else { panic!("{sql}") };
            assert!(error.contains("authoriz"), "{sql}: {error}");
        }
    }

    #[test]
    fn reports_bad_sql_and_bad_files() {
        let db = database("create table t (a);");
        let Err(Error::Query(error)) = query(&db, "select * from nope", &[]) else {
            panic!()
        };
        assert!(error.contains("no such table"), "{error}");
        let junk = b"not a database, but long enough to be one".repeat(10);
        assert!(matches!(query(&junk, "select 1", &[]), Err(Error::Database(_))));
    }
}
