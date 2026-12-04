//! CSV files with typed columns, guessed the way priel's `load` guesses
//! them.
//!
//! priel only reads CSV files from paths, so this reimplements the rules its
//! documentation gives for files that Typst reads through its `World`.

use csv::{ByteRecord, ReaderBuilder};

use crate::{Cell, Date, Table};

/// What the user says about a CSV file; `None` leaves it to the guess.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// Whether the first record names the columns.
    pub header: Option<bool>,
    /// The byte between fields.
    pub delimiter: Option<u8>,
}

/// Reads a CSV file and types each of its columns.
///
/// - The delimiter is the candidate whose first record has the most fields
///   (more than one), among those that give most sampled records that many
///   fields. Ties go to `,`, `;`, tab, `|` in that order.
/// - A column holds dates if every sampled value is a date in one format:
///   `YYYY-MM-DD`, `DD.MM.YYYY`, then `M/D/YYYY` before `D/M/YYYY`.
/// - The first record is data, not a header, if some column is typed (not
///   text) and every typed column's first value has that type too.
/// - A column is an integer column if every value is an integer, else a
///   float column if every value is a number, else a boolean column for
///   `true` and `false`, else a date column, else a text column. Empty fields
///   are null.
pub fn read(bytes: &[u8], options: Options) -> Result<Table, String> {
    let delimiter = options.delimiter.unwrap_or_else(|| sniff_delimiter(bytes));
    let records = ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .from_reader(bytes)
        .into_byte_records()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let Some((first, rest)) = records.split_first() else {
        return Ok(Table::default());
    };

    let dates: Vec<Option<DateFormat>> = (0..first.len())
        .map(|c| match options.header {
            Some(false) => date_format(sample(&records), c),
            _ => date_format(sample(rest), c),
        })
        .collect();
    let header = options.header.unwrap_or_else(|| {
        let mut typed = false;
        let mut fits = true;
        for (c, &format) in dates.iter().enumerate() {
            let ty = column_type(sample(rest), c, format);
            if ty != Some(Type::Str) && ty.is_some() {
                typed = true;
                let own = first.get(c).unwrap_or_default();
                fits &= own.is_empty() || merge(ty, value_type(own, format)) == ty;
            }
        }
        !(typed && fits)
    });

    let (columns, data) = if header {
        let mut names: Vec<String> = Vec::with_capacity(first.len());
        for (i, raw) in first.iter().enumerate() {
            let name = std::str::from_utf8(raw).map_err(|_| {
                format!("column {} has a header that is not UTF-8", i + 1)
            })?;
            if name.is_empty() {
                return Err(format!("column {} has an empty header", i + 1));
            }
            if names.iter().any(|n| n == name) {
                return Err(format!("column `{name}` appears twice"));
            }
            names.push(name.into());
        }
        (names, rest)
    } else {
        ((1..=first.len()).map(|i| format!("column{i}")).collect(), records.as_slice())
    };

    let types: Vec<Type> = (0..columns.len())
        .map(|c| column_type(data, c, dates[c]).unwrap_or(Type::Str))
        .collect();
    let mut rows = Vec::with_capacity(data.len());
    for record in data {
        let mut row = Vec::with_capacity(columns.len());
        for (c, &ty) in types.iter().enumerate() {
            let value = record.get(c).unwrap_or_default();
            row.push(cell(value, ty, dates[c]).ok_or_else(|| {
                let line = record.position().map_or(0, |p| p.line());
                format!("value in line {line}, column {} is not valid UTF-8", c + 1)
            })?);
        }
        rows.push(row);
    }
    Ok(Table { columns, rows })
}

/// How many records the delimiter, date and header guesses look at.
const SAMPLE_RECORDS: usize = 100;

fn sample(records: &[ByteRecord]) -> &[ByteRecord] {
    &records[..records.len().min(SAMPLE_RECORDS)]
}

fn sniff_delimiter(bytes: &[u8]) -> u8 {
    let mut best: Option<(usize, usize, u8)> = None;
    for delimiter in *b",;\t|" {
        let records: Vec<ByteRecord> = ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(delimiter)
            .from_reader(bytes)
            .into_byte_records()
            .take(SAMPLE_RECORDS)
            .map_while(Result::ok)
            .collect();
        let width = records.first().map_or(0, ByteRecord::len);
        let agree = records.iter().filter(|r| r.len() == width).count();
        if width > 1 && best.is_none_or(|(a, w, _)| (agree, width) > (a, w)) {
            best = Some((agree, width, delimiter));
        }
    }
    best.map_or(b',', |(.., delimiter)| delimiter)
}

/// The type of a column's non-empty values, or `None` if all are empty.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Type {
    Int,
    Float,
    Bool,
    Date,
    Str,
}

fn column_type(
    records: &[ByteRecord],
    column: usize,
    dates: Option<DateFormat>,
) -> Option<Type> {
    records
        .iter()
        .filter_map(|r| r.get(column))
        .filter(|v| !v.is_empty())
        .fold(None, |ty, value| merge(ty, value_type(value, dates)))
}

fn merge(ty: Option<Type>, value: Type) -> Option<Type> {
    Some(match (ty, value) {
        (None, value) => value,
        (Some(a), b) if a == b => a,
        (Some(Type::Int | Type::Float), Type::Int | Type::Float) => Type::Float,
        _ => Type::Str,
    })
}

fn value_type(value: &[u8], dates: Option<DateFormat>) -> Type {
    if parse_int(value).is_some() {
        Type::Int
    } else if parse_float(value).is_some() {
        Type::Float
    } else if parse_bool(value).is_some() {
        Type::Bool
    } else if dates.is_some_and(|f| f.parse(value).is_some()) {
        Type::Date
    } else {
        Type::Str
    }
}

/// The value as a cell of a column of type `ty`; `None` if it is text that
/// is not UTF-8.
fn cell(value: &[u8], ty: Type, dates: Option<DateFormat>) -> Option<Cell> {
    if value.is_empty() {
        return Some(Cell::Null);
    }
    // The column type fits every value, so only text can fail to parse.
    Some(match ty {
        Type::Int => parse_int(value).map_or(Cell::Null, Cell::Int),
        Type::Float => parse_float(value).map_or(Cell::Null, Cell::Float),
        Type::Bool => parse_bool(value).map_or(Cell::Null, Cell::Bool),
        Type::Date => dates.and_then(|f| f.parse(value)).map_or(Cell::Null, Cell::Date),
        Type::Str => Cell::Str(std::str::from_utf8(value).ok()?.into()),
    })
}

/// An optional sign, then digits.
fn parse_int(value: &[u8]) -> Option<i64> {
    let digits = value.strip_prefix(b"-").or(value.strip_prefix(b"+")).unwrap_or(value);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(value).ok()?.parse().ok()
}

/// A number with at least one digit, so words like `inf` stay text.
fn parse_float(value: &[u8]) -> Option<f64> {
    if !value.iter().any(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(value).ok()?.parse().ok()
}

fn parse_bool(value: &[u8]) -> Option<bool> {
    match value {
        b"true" => Some(true),
        b"false" => Some(false),
        _ => None,
    }
}

/// How dates are written in a column.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum DateFormat {
    /// `2024-08-10`
    Iso,
    /// `10.08.2024`, with one or two digits for day and month.
    DayDotMonth,
    /// `10/08/2024`
    DaySlashMonth,
    /// `08/10/2024`
    MonthSlashDay,
}

impl DateFormat {
    fn parse(self, text: &[u8]) -> Option<Date> {
        let (year, month, day) = match self {
            Self::Iso => {
                let [y0, y1, y2, y3, b'-', m0, m1, b'-', d0, d1] = *text else {
                    return None;
                };
                (digits(&[y0, y1, y2, y3])?, digits(&[m0, m1])?, digits(&[d0, d1])?)
            }
            Self::DayDotMonth => {
                let (day, month, year) = three_parts(text, b'.')?;
                (year, month, day)
            }
            Self::DaySlashMonth => {
                let (day, month, year) = three_parts(text, b'/')?;
                (year, month, day)
            }
            Self::MonthSlashDay => {
                let (month, day, year) = three_parts(text, b'/')?;
                (year, month, day)
            }
        };
        Date::new(year.try_into().ok()?, month.try_into().ok()?, day.try_into().ok()?)
    }
}

/// The format every non-empty value of the column parses in, if any.
fn date_format(records: &[ByteRecord], column: usize) -> Option<DateFormat> {
    let fits = |format: DateFormat| {
        records
            .iter()
            .filter_map(|r| r.get(column))
            .filter(|v| !v.is_empty())
            .all(|v| format.parse(v).is_some())
    };
    [
        DateFormat::Iso,
        DateFormat::DayDotMonth,
        // Where both slash orders fit, the US order wins.
        DateFormat::MonthSlashDay,
        DateFormat::DaySlashMonth,
    ]
    .into_iter()
    .find(|&format| fits(format))
}

/// `a<sep>b<sep>yyyy` with one or two digits in `a` and `b`.
fn three_parts(text: &[u8], sep: u8) -> Option<(u32, u32, u32)> {
    let mut parts = text.split(|&b| b == sep);
    let (a, b, year) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some()
        || !(1..=2).contains(&a.len())
        || !(1..=2).contains(&b.len())
        || year.len() != 4
    {
        return None;
    }
    Some((digits(a)?, digits(b)?, digits(year)?))
}

fn digits(text: &[u8]) -> Option<u32> {
    text.iter()
        .try_fold(0, |n, &b| b.is_ascii_digit().then(|| n * 10 + u32::from(b - b'0')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_str(text: &str) -> Table {
        read(text.as_bytes(), Options::default()).unwrap()
    }

    #[test]
    fn types_columns() {
        let table = read_str("a,b,c,d,e\n1,1.5,true,2024-01-15,x\n-2,3,false,,\n");
        assert_eq!(table.columns, ["a", "b", "c", "d", "e"]);
        let day = Date { year: 2024, month: 1, day: 15 };
        assert_eq!(
            table.rows,
            [
                vec![
                    Cell::Int(1),
                    Cell::Float(1.5),
                    Cell::Bool(true),
                    Cell::Date(day),
                    Cell::Str("x".into())
                ],
                vec![
                    Cell::Int(-2),
                    Cell::Float(3.0),
                    Cell::Bool(false),
                    Cell::Null,
                    Cell::Null
                ],
            ]
        );
    }

    #[test]
    fn mixed_columns_are_text() {
        let table = read_str("a\n1\nx\n");
        assert_eq!(table.rows, [[Cell::Str("1".into())], [Cell::Str("x".into())]]);
    }

    #[test]
    fn sniffs_delimiters() {
        let table = read_str("a;b\n1,5;2\n");
        assert_eq!(table.columns, ["a", "b"]);
        assert_eq!(table.rows, [[Cell::Str("1,5".into()), Cell::Int(2)]]);
        let table = read_str("a\tb\n1\t2\n");
        assert_eq!(table.rows, [[Cell::Int(1), Cell::Int(2)]]);
    }

    #[test]
    fn detects_missing_headers() {
        let table = read_str("1,x\n2,y\n");
        assert_eq!(table.columns, ["column1", "column2"]);
        assert_eq!(table.rows.len(), 2);
        // A file of text columns looks like it has a header.
        assert_eq!(read_str("x,y\nz,w\n").columns, ["x", "y"]);
        let options = Options { header: Some(false), delimiter: None };
        let table = read(b"x,y\nz,w\n", options).unwrap();
        assert_eq!(table.columns, ["column1", "column2"]);
    }

    #[test]
    fn reads_date_formats() {
        let day = Cell::Date(Date { year: 2024, month: 8, day: 10 });
        assert_eq!(read_str("d\n10.08.2024\n").rows, [[day.clone()]]);
        // Both slash orders fit, so the US order wins.
        let us = Cell::Date(Date { year: 2024, month: 10, day: 8 });
        assert_eq!(read_str("d\n10/08/2024\n").rows, [[us]]);
        assert_eq!(read_str("d\n10/08/2024\n13/08/2024\n").rows[0], [day]);
        assert_eq!(read_str("d\n2024-02-30\n").rows, [[Cell::Str("2024-02-30".into())]]);
    }

    #[test]
    fn rejects_bad_headers() {
        assert!(read(b"a,a\nx,y\n", Options::default()).unwrap_err().contains("twice"));
        assert!(read(b"a,b\n1\n", Options::default()).is_err());
    }
}
