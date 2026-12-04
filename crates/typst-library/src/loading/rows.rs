use typst_data::{Cell, Table};

use crate::foundations::{Array, Bytes, Datetime, Dict, IntoValue, Value};

/// Turns a table into an array with one dictionary per row, mapping column
/// names to values.
pub fn rows(table: Table) -> Array {
    let Table { columns, rows } = table;
    rows.into_iter()
        .map(|row| {
            let dict: Dict = columns
                .iter()
                .zip(row)
                .map(|(column, cell)| (column.as_str().into(), value(cell)))
                .collect();
            dict.into_value()
        })
        .collect()
}

/// Turns a cell into a Typst value.
pub fn value(cell: Cell) -> Value {
    let datetime =
        |datetime: Option<Datetime>| datetime.map_or(Value::None, Value::Datetime);
    match cell {
        Cell::Null => Value::None,
        Cell::Bool(v) => v.into_value(),
        Cell::Int(v) => v.into_value(),
        Cell::Float(v) => v.into_value(),
        Cell::Str(v) => v.into_value(),
        Cell::Bytes(v) => Bytes::new(v).into_value(),
        Cell::Date(d) => datetime(Datetime::from_ymd(d.year, d.month, d.day)),
        Cell::Time(t) => datetime(Datetime::from_hms(t.hour, t.minute, t.second)),
        Cell::Datetime(d, t) => datetime(Datetime::from_ymd_hms(
            d.year, d.month, d.day, t.hour, t.minute, t.second,
        )),
    }
}
