//! Data sources beyond plain text formats: typed CSV files, SQLite
//! databases, Parquet files and queries in the priel pipeline language.
//!
//! Every source but CSV is behind a Cargo feature of the same name, and none
//! is on by default. Sources take bytes, never paths, so the caller decides
//! how files are read. Results are [`Table`]s, which know nothing of Typst.

pub mod csv;
#[cfg(feature = "parquet")]
pub mod parquet;
#[cfg(feature = "priel")]
pub mod priel;
#[cfg(feature = "sqlite")]
pub mod sqlite;

/// Rows of values under named columns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// The column names, in order.
    pub columns: Vec<String>,
    /// The rows, each with one cell per column.
    pub rows: Vec<Vec<Cell>>,
}

/// One value in a [`Table`].
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Bytes(Vec<u8>),
    Date(Date),
    /// A time of day.
    Time(Time),
    /// A date and a time of day, without a time zone.
    Datetime(Date, Time),
}

/// A day in the proleptic Gregorian calendar.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
}

impl Date {
    /// The date, if it exists.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Date> {
        let date = Date { year, month, day };
        (day > 0 && Date::from_days(date.to_days()) == Some(date)).then_some(date)
    }

    /// The date `days` days after 1970-01-01.
    pub fn from_days(days: i64) -> Option<Date> {
        // Howard Hinnant's `civil_from_days`.
        let z = days.checked_add(719_468)?;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = yoe + era * 400 + i64::from(month <= 2);
        Some(Date { year: i32::try_from(year).ok()?, month, day })
    }

    /// Days since 1970-01-01.
    pub fn to_days(self) -> i64 {
        // Howard Hinnant's `days_from_civil`.
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let yoe = year.rem_euclid(400);
        let month = i64::from(self.month);
        let mp = if month > 2 { month - 3 } else { month + 9 };
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
}

impl std::fmt::Display for Date {
    /// `2024-01-15`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A time of day.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Time {
    /// The time `seconds` after midnight, wrapping around at the next one.
    pub fn of_day(seconds: i64) -> Time {
        let seconds = seconds.rem_euclid(86_400);
        Time {
            hour: (seconds / 3600) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
        }
    }
}

impl std::fmt::Display for Time {
    /// `09:30:00`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

impl Cell {
    /// The moment `amount` units of `per_second` after 1970-01-01 00:00,
    /// truncated to the second.
    pub fn from_timestamp(amount: i64, per_second: i64) -> Cell {
        let seconds = amount.div_euclid(per_second);
        let (days, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
        match Date::from_days(days) {
            Some(date) => Cell::Datetime(date, Time::of_day(second)),
            None => Cell::Null,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_round_trip() {
        for days in [-719_468, -1, 0, 1, 59, 60, 11_016, 19_723, 2_932_896] {
            let date = Date::from_days(days).unwrap();
            assert_eq!(date.to_days(), days, "{date:?}");
        }
        assert_eq!(Date::from_days(0), Some(Date { year: 1970, month: 1, day: 1 }));
        assert_eq!(Date::from_days(19_723), Some(Date { year: 2024, month: 1, day: 1 }));
        assert_eq!(Date::from_days(-1), Some(Date { year: 1969, month: 12, day: 31 }));
    }

    #[test]
    fn timestamps_before_the_epoch() {
        let cell = Cell::from_timestamp(-1, 1);
        let date = Date { year: 1969, month: 12, day: 31 };
        let time = Time { hour: 23, minute: 59, second: 59 };
        assert_eq!(cell, Cell::Datetime(date, time));
    }
}
