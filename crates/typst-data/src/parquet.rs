//! Apache Parquet files.

use parquet::file::reader::FileReader;
use parquet::file::serialized_reader::SerializedFileReader;
use parquet::record::Field;

use crate::{Cell, Date, Table, Time};

/// Reads every row of the Parquet file `file`.
///
/// Nested values (groups, lists and maps) become their text form.
pub fn read(file: impl AsRef<[u8]> + Send + 'static) -> Result<Table, String> {
    let reader = SerializedFileReader::new(bytes::Bytes::from_owner(file))
        .map_err(|e| e.to_string())?;
    let schema = reader.metadata().file_metadata().schema_descr();
    let columns = schema
        .root_schema()
        .get_fields()
        .iter()
        .map(|field| field.name().to_string())
        .collect();
    let mut rows = Vec::new();
    for row in reader.get_row_iter(None).map_err(|e| e.to_string())? {
        let row = row.map_err(|e| e.to_string())?;
        rows.push(row.get_column_iter().map(|(_, field)| cell(field)).collect());
    }
    Ok(Table { columns, rows })
}

fn cell(field: &Field) -> Cell {
    match field {
        Field::Null => Cell::Null,
        Field::Bool(v) => Cell::Bool(*v),
        Field::Byte(v) => Cell::Int((*v).into()),
        Field::Short(v) => Cell::Int((*v).into()),
        Field::Int(v) => Cell::Int((*v).into()),
        Field::Long(v) => Cell::Int(*v),
        Field::UByte(v) => Cell::Int((*v).into()),
        Field::UShort(v) => Cell::Int((*v).into()),
        Field::UInt(v) => Cell::Int((*v).into()),
        Field::ULong(v) => i64::try_from(*v).map_or(Cell::Float(*v as f64), Cell::Int),
        Field::Float16(v) => Cell::Float(v.to_f64()),
        Field::Float(v) => Cell::Float((*v).into()),
        Field::Double(v) => Cell::Float(*v),
        Field::Decimal(_) => field.to_string().parse().map_or(Cell::Null, Cell::Float),
        Field::Str(v) => Cell::Str(v.clone()),
        Field::Bytes(v) => Cell::Bytes(v.data().to_vec()),
        Field::Date(days) => {
            Date::from_days((*days).into()).map_or(Cell::Null, Cell::Date)
        }
        Field::TimeMillis(v) => Cell::Time(Time::of_day((*v / 1_000).into())),
        Field::TimeMicros(v) => Cell::Time(Time::of_day(*v / 1_000_000)),
        Field::TimestampMillis(v) => Cell::from_timestamp(*v, 1_000),
        Field::TimestampMicros(v) => Cell::from_timestamp(*v, 1_000_000),
        Field::Group(_) | Field::ListInternal(_) | Field::MapInternal(_) => {
            Cell::Str(field.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values_of_every_kind() {
        let table = read(include_bytes!("../../../tests/data/sales.parquet")).unwrap();
        assert_eq!(
            table.columns,
            ["region", "product", "amount", "day", "sold_at", "paid", "units"]
        );
        let day = Date { year: 2024, month: 1, day: 15 };
        let time = Time { hour: 9, minute: 30, second: 0 };
        assert_eq!(
            table.rows[0],
            [
                Cell::Str("North".into()),
                Cell::Str("Tea".into()),
                Cell::Float(120.5),
                Cell::Date(day),
                Cell::Datetime(day, time),
                Cell::Bool(true),
                Cell::Int(3),
            ]
        );
        assert_eq!(table.rows[1][6], Cell::Null);
    }

    #[test]
    fn reports_bad_files() {
        assert!(read(b"PAR1 but not really").is_err());
    }
}
