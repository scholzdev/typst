use std::cmp::Ordering;
use std::hash::Hash;
use std::ops::{Add, Sub};

use arrayvec::ArrayVec;
use comemo::Tracked;
use ecow::{EcoString, EcoVec, eco_format};
use time::error::{Format, InvalidFormatDescription};
use time::macros::format_description;
use time::{Month, PrimitiveDateTime, format_description};

use crate::World;
use crate::diag::{HintedStrResult, StrResult, bail};
use crate::engine::Engine;
use crate::foundations::{
    Cast, Context, Dict, Duration, Repr, Smart, Str, Value, cast, func, repr, scope, ty,
};
use crate::text::{Lang, TextElem};

/// Represents a date, a time, or a combination of both.
///
/// Can be created by either specifying a custom datetime using this type's
/// constructor function or getting the current date with @datetime.today.
///
/// = Example <example>
/// ```example
/// #let date = datetime(
///   year: 2020,
///   month: 10,
///   day: 4,
/// )
///
/// #date.display() \
/// #date.display(
///   "y:[year repr:last_two]"
/// )
///
/// #let time = datetime(
///   hour: 18,
///   minute: 2,
///   second: 23,
/// )
///
/// #time.display() \
/// #time.display(
///   "h:[hour repr:12][period]"
/// )
/// ```
///
/// = Datetime and Duration <datetime-and-duration>
/// You can get a @duration[duration] by subtracting two datetime:
///
/// ```example
/// #let first-of-march = datetime(day: 1, month: 3, year: 2024)
/// #let first-of-jan = datetime(day: 1, month: 1, year: 2024)
/// #let distance = first-of-march - first-of-jan
/// #distance.hours()
/// ```
///
/// You can also add/subtract a datetime and a duration to retrieve a new,
/// offset datetime:
///
/// ```example
/// #let date = datetime(day: 1, month: 3, year: 2024)
/// #let two-days = duration(days: 2)
/// #let two-days-earlier = date - two-days
/// #let two-days-later = date + two-days
///
/// #date.display() \
/// #two-days-earlier.display() \
/// #two-days-later.display()
/// ```
///
/// = Format <format>
/// You can specify a customized formatting using the
/// @datetime.display[`display`] method. The format of a datetime is specified
/// by providing _components_ with a specified number of _modifiers_. A
/// component represents a certain part of the datetime that you want to
/// display, and with the help of modifiers you can define how you want to
/// display that component. In order to display a component, you wrap the name
/// of the component in square brackets (e.g. `[[year]]` will display the year).
/// In order to add modifiers, you add a space after the component name followed
/// by the name of the modifier, a colon and the value of the modifier (e.g.
/// `[[month repr:short]]` will display the short representation of the month).
///
/// The possible combination of components and their respective modifiers is as
/// follows:
///
/// - `year`: Displays the year of the datetime.
///   - `base`: Can be either `calendar` or `iso_week`. Specifies whether the
///     year is based on the Gregorian calendar or the ISO week number.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     year is padded.
///   - `repr` Can be either `full` in which case the full year is displayed or
///     `last_two` in which case only the last two digits are displayed.
///   - `sign`: Can be either `automatic` or `mandatory`. Specifies when the
///     sign should be displayed.
/// - `month`: Displays the month of the datetime.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     month is padded.
///   - `repr`: Can be either `numerical`, `long` or `short`. Specifies if the
///     month should be displayed as a number or a word. When
///     choosing the word representation, only English is displayed. For
///     localized names, use the named arguments of @datetime.display.
/// - `day`: Displays the day of the datetime.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     day is padded.
/// - `week_number`: Displays the week number of the datetime.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     week number is padded.
///   - `repr`: Can be either `ISO`, `sunday` or `monday`. In the case of `ISO`,
///     week numbers are between 1 and 53, while the other ones are between 0
///     and 53.
/// - `weekday`: Displays the weekday of the date.
///   - `repr` Can be either `long`, `short`, `sunday` or `monday`. In the case
///     of `long` and `short`, the corresponding English name will be displayed
///     (same as for the month; use the named arguments of @datetime.display for
///     other languages). In
///     the case of `sunday` and `monday`, the numerical value will be displayed
///     (assuming Sunday and Monday as the first day of the week, respectively).
///   - `one_indexed`: Can be either `true` or `false`. Defines whether the
///     numerical representation of the week starts with 0 or 1.
/// - `hour`: Displays the hour of the date.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     hour is padded.
///   - `repr`: Can be either `24` or `12`. Changes whether the hour is
///     displayed in the 24-hour or 12-hour format.
/// - `period`: The AM/PM part of the hour
///   - `case`: Can be `lower` to display it in lower case and `upper` to
///     display it in upper case.
/// - `minute`: Displays the minute of the date.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     minute is padded.
/// - `second`: Displays the second of the date.
///   - `padding`: Can be either `zero`, `space` or `none`. Specifies how the
///     second is padded.
///
/// #link("https://time-rs.github.io/book/api/format-description.html#components")[See here]
/// for more details on the supported syntax.
///
/// Keep in mind that not always all components can be used. For example, if you
/// create a new datetime with `{datetime(year: 2023, month: 10, day: 13)}`, it
/// will be stored as a plain date internally, meaning that you cannot use
/// components such as `hour` or `minute`, which would only work on datetimes
/// that have a specified time.
#[ty(scope, cast, since = "0.5.0")]
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum Datetime {
    /// Representation as a date.
    Date(time::Date),
    /// Representation as a time.
    Time(time::Time),
    /// Representation as a combination of date and time.
    Datetime(time::PrimitiveDateTime),
}

impl Datetime {
    /// Create a datetime from year, month, and day.
    pub fn from_ymd(year: i32, month: u8, day: u8) -> Option<Self> {
        Some(Datetime::Date(
            time::Date::from_calendar_date(year, time::Month::try_from(month).ok()?, day)
                .ok()?,
        ))
    }

    /// Create a datetime from hour, minute, and second.
    pub fn from_hms(hour: u8, minute: u8, second: u8) -> Option<Self> {
        Some(Datetime::Time(time::Time::from_hms(hour, minute, second).ok()?))
    }

    /// Create a datetime from day and time.
    pub fn from_ymd_hms(
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Option<Self> {
        let date =
            time::Date::from_calendar_date(year, time::Month::try_from(month).ok()?, day)
                .ok()?;
        let time = time::Time::from_hms(hour, minute, second).ok()?;
        Some(Datetime::Datetime(PrimitiveDateTime::new(date, time)))
    }

    /// Try to parse a dictionary as a TOML date.
    pub fn from_toml_dict(dict: &Dict) -> Option<Self> {
        if dict.len() != 1 {
            return None;
        }

        let Ok(Value::Str(string)) = dict.get("$__toml_private_datetime") else {
            return None;
        };

        if let Ok(d) = time::PrimitiveDateTime::parse(
            string,
            &format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z"),
        ) {
            Self::from_ymd_hms(
                d.year(),
                d.month() as u8,
                d.day(),
                d.hour(),
                d.minute(),
                d.second(),
            )
        } else if let Ok(d) = time::PrimitiveDateTime::parse(
            string,
            &format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]"),
        ) {
            Self::from_ymd_hms(
                d.year(),
                d.month() as u8,
                d.day(),
                d.hour(),
                d.minute(),
                d.second(),
            )
        } else if let Ok(d) =
            time::Date::parse(string, &format_description!("[year]-[month]-[day]"))
        {
            Self::from_ymd(d.year(), d.month() as u8, d.day())
        } else if let Ok(d) =
            time::Time::parse(string, &format_description!("[hour]:[minute]:[second]"))
        {
            Self::from_hms(d.hour(), d.minute(), d.second())
        } else {
            None
        }
    }

    /// Parses an ISO 8601 date (`2026-12-04`), time (`14:30` or `14:30:15`)
    /// or both, separated by `T` or a space.
    fn parse_iso(text: &str) -> HintedStrResult<Self> {
        let date = |text: &str| {
            time::Date::parse(text, format_description!("[year]-[month]-[day]")).ok()
        };
        let time = |text: &str| {
            time::Time::parse(text, format_description!("[hour]:[minute]:[second]"))
                .or_else(|_| {
                    time::Time::parse(text, format_description!("[hour]:[minute]"))
                })
                .ok()
        };
        let parsed = match text.split_once(['T', ' ']) {
            Some((d, t)) => date(d)
                .zip(time(t))
                .map(|(d, t)| Self::Datetime(PrimitiveDateTime::new(d, t))),
            None if text.contains(':') => time(text).map(Self::Time),
            None => date(text).map(Self::Date),
        };
        match parsed {
            Some(datetime) => Ok(datetime),
            None => bail!(
                "invalid datetime: `{text}`";
                hint: "use a date like `2026-12-04`, a time like `14:30` or `14:30:15`, or both, as in `2026-12-04T14:30`";
            ),
        }
    }

    /// Which kind of variant this datetime stores.
    pub fn kind(&self) -> &'static str {
        match self {
            Datetime::Datetime(_) => "datetime",
            Datetime::Date(_) => "date",
            Datetime::Time(_) => "time",
        }
    }
}

#[expect(clippy::too_many_arguments)]
#[scope]
impl Datetime {
    /// Creates a new datetime.
    ///
    /// You can specify the @datetime[datetime] using a year, month, day, hour,
    /// minute, and second.
    ///
    /// _Note_: Depending on which components of the datetime you specify, Typst
    /// will store it in one of the following three ways:
    /// - If you specify year, month and day, Typst will store just a date.
    /// - If you specify hour, minute and second, Typst will store just a time.
    /// - If you specify all of year, month, day, hour, minute and second, Typst
    ///   will store a full datetime.
    ///
    /// Depending on how it is stored, the @datetime.display[`display`] method
    /// will choose a different formatting by default.
    ///
    /// ```example
    /// #datetime(
    ///   year: 2012,
    ///   month: 8,
    ///   day: 3,
    /// ).display()
    /// ```
    ///
    /// You can also give the datetime as an ISO 8601 string: a date like
    /// `{"2012-08-03"}`, a time like `{"14:30"}` or `{"14:30:15"}`, or both,
    /// separated by `T` or a space.
    ///
    /// ```example
    /// #datetime("2012-08-03").display() \
    /// #datetime("2012-08-03T14:30").display()
    /// ```
    #[func(constructor, since = "0.5.0")]
    pub fn construct(
        /// An ISO 8601 date, time or both. Cannot be combined with the
        /// arguments for single components.
        #[default]
        text: Option<Str>,
        /// The year of the datetime.
        #[named]
        year: Option<i32>,
        /// The month of the datetime.
        #[named]
        month: Option<Month>,
        /// The day of the datetime.
        #[named]
        day: Option<u8>,
        /// The hour of the datetime.
        #[named]
        hour: Option<u8>,
        /// The minute of the datetime.
        #[named]
        minute: Option<u8>,
        /// The second of the datetime.
        #[named]
        second: Option<u8>,
    ) -> HintedStrResult<Datetime> {
        fn format_missing_args(args: ArrayVec<&str, 3>) -> EcoString {
            match args.as_slice() {
                [] => unreachable!(),
                [arg] => eco_format!("the {arg} argument"),
                [arg1, arg2] => eco_format!("the {arg1} and {arg2} arguments"),
                [args @ .., tail] => {
                    eco_format!("the {}, and {tail} arguments", args.join(", "))
                }
            }
        }

        if let Some(text) = text {
            if year.is_some()
                || month.is_some()
                || day.is_some()
                || hour.is_some()
                || minute.is_some()
                || second.is_some()
            {
                bail!("a datetime string cannot be combined with single components");
            }
            return Self::parse_iso(&text);
        }

        let time = match (hour, minute, second) {
            (Some(hour), Some(minute), Some(second)) => {
                match time::Time::from_hms(hour, minute, second) {
                    Ok(time) => Some(time),
                    Err(_) => bail!("time is invalid"),
                }
            }
            (None, None, None) => None,
            (hour, minute, second) => {
                let args = [
                    if hour.is_none() { Some("`hour`") } else { None },
                    if minute.is_none() { Some("`minute`") } else { None },
                    if second.is_none() { Some("`second`") } else { None },
                ];
                bail!(
                    "time is incomplete";
                    hint: "add {} to get a valid time",
                    format_missing_args(args.into_iter().flatten().collect());
                )
            }
        };

        let date = match (year, month, day) {
            (Some(year), Some(month), Some(day)) => {
                match time::Date::from_calendar_date(year, month, day) {
                    Ok(date) => Some(date),
                    Err(_) => bail!("date is invalid"),
                }
            }
            (None, None, None) => None,
            (year, month, day) => {
                let args = [
                    if year.is_none() { Some("`year`") } else { None },
                    if month.is_none() { Some("`month`") } else { None },
                    if day.is_none() { Some("`day`") } else { None },
                ];
                bail!(
                    "date is incomplete";
                    hint: "add {} to get a valid date",
                    format_missing_args(args.into_iter().flatten().collect());
                )
            }
        };

        Ok(match (date, time) {
            (Some(date), Some(time)) => {
                Datetime::Datetime(PrimitiveDateTime::new(date, time))
            }
            (Some(date), None) => Datetime::Date(date),
            (None, Some(time)) => Datetime::Time(time),
            (None, None) => {
                bail!(
                    "at least one of date or time must be fully specified";
                    hint: "add the `hour`, `minute`, and `second` arguments to get a valid time";
                    hint: "add the `year`, `month`, and `day` arguments to get a valid date";
                )
            }
        })
    }

    /// Returns the current date.
    ///
    /// In the CLI, this can be overridden with the `--creation-timestamp`
    /// argument or by setting the
    /// #link("https://reproducible-builds.org/specs/source-date-epoch/")[`SOURCE_DATE_EPOCH`]
    /// environment variable. In both cases, the value should be given as a UNIX
    /// timestamp.
    ///
    /// ```example
    /// Today's date is
    /// #datetime.today().display().
    /// ```
    #[func(since = "0.5.0")]
    pub fn today(
        engine: &mut Engine,
        /// An offset to apply to the current UTC date. If set to `{auto}`, the
        /// offset will be the local offset.
        ///
        /// When an integer offset is given, it will be treated as a duration in
        /// hours.
        #[named]
        #[default]
        offset: Smart<TodayOffset>,
    ) -> StrResult<Datetime> {
        let offset = offset.custom().map(|v| v.0);
        Ok(engine.world.today(offset).ok_or("unable to get the current date")?)
    }

    /// Displays the datetime in a specified format.
    ///
    /// Depending on whether you have defined just a date, a time or both, the
    /// default format will be different. If you specified a date, it will be
    /// `[[year]-[month]-[day]]`. If you specified a time, it will be
    /// `[[hour]:[minute]:[second]]`. In the case of a datetime, it will be
    /// `[[year]-[month]-[day] [hour]:[minute]:[second]]`.
    ///
    /// See the @datetime:format[format syntax] for more information.
    ///
    /// # Localized dates
    /// Instead of a pattern, you can pick which parts of the date to show
    /// (`weekday`, `day`, `month`, `year`) or a preset `style`. The language
    /// decides the order, separators and names. English and German are
    /// supported; other languages fall back to English. The language is
    /// `lang` if given, else the text language in @context[context], else
    /// English. A pattern cannot be combined with `style` or the date parts,
    /// and `style` cannot be combined with the date parts. These options show
    /// the date only, never the time, and require a datetime with a date.
    ///
    /// ```example
    /// #let d = datetime(year: 2026, month: 12, day: 6)
    /// #d.display(day: auto, month: "long", year: auto) \
    /// #d.display(weekday: "short", day: auto, month: "short") \
    /// #d.display(style: "long") \
    /// #d.display(style: "full", lang: "de")
    /// ```
    #[func(since = "0.5.0")]
    pub fn display(
        &self,
        context: Tracked<Context>,
        /// The format used to display the datetime.
        #[default]
        pattern: Smart<DisplayPattern>,
        /// A preset: `{"short"}`, `{"medium"}`, `{"long"}` or `{"full"}`.
        #[named]
        style: Option<DateStyle>,
        /// How to show the weekday: `{"long"}` or `{"short"}`.
        #[named]
        weekday: Option<WeekdayWidth>,
        /// How to show the day: `{auto}` (numeric), `{"numeric"}`,
        /// `{"two-digit"}` or `{"ordinal"}`.
        #[named]
        day: Option<Smart<DayWidth>>,
        /// How to show the month: `{"long"}`, `{"short"}`, `{"numeric"}` or
        /// `{"two-digit"}`.
        #[named]
        month: Option<MonthWidth>,
        /// How to show the year: `{auto}` (full) or `{"two-digit"}`.
        #[named]
        year: Option<Smart<YearWidth>>,
        /// The language of the names and the order. Defaults to the text
        /// language in context.
        #[named]
        lang: Option<Lang>,
    ) -> StrResult<EcoString> {
        let has_parts =
            weekday.is_some() || day.is_some() || month.is_some() || year.is_some();
        if style.is_some() || has_parts {
            if !matches!(pattern, Smart::Auto) {
                bail!("cannot combine a pattern with `style` or date parts");
            }
            if style.is_some() && has_parts {
                bail!(
                    "cannot combine `style` with date parts, a style picks the parts itself"
                );
            }
            let date = match self {
                Self::Date(date) => *date,
                Self::Datetime(datetime) => datetime.date(),
                Self::Time(_) => bail!("cannot display a date: the datetime has no date"),
            };
            let (weekday, day, month, year) = match style {
                Some(DateStyle::Short) => (
                    None,
                    Some(DayWidth::TwoDigit),
                    Some(MonthWidth::TwoDigit),
                    Some(YearWidth::Full),
                ),
                Some(DateStyle::Medium) => (
                    None,
                    Some(DayWidth::Numeric),
                    Some(MonthWidth::Short),
                    Some(YearWidth::Full),
                ),
                Some(DateStyle::Long) => (
                    None,
                    Some(DayWidth::Ordinal),
                    Some(MonthWidth::Long),
                    Some(YearWidth::Full),
                ),
                Some(DateStyle::Full) => (
                    Some(WeekdayWidth::Long),
                    Some(DayWidth::Ordinal),
                    Some(MonthWidth::Long),
                    Some(YearWidth::Full),
                ),
                None => (
                    weekday,
                    day.map(|d| d.unwrap_or(DayWidth::Numeric)),
                    month,
                    year.map(|y| y.unwrap_or(YearWidth::Full)),
                ),
            };
            let locale = Locale::resolve(lang, context);
            return Ok(locale.format(date, weekday, day, month, year));
        }

        let pat = |s| format_description::parse_borrowed::<2>(s).unwrap();
        let result = match pattern {
            Smart::Auto => match self {
                Self::Date(date) => date.format(&pat("[year]-[month]-[day]")),
                Self::Time(time) => time.format(&pat("[hour]:[minute]:[second]")),
                Self::Datetime(datetime) => {
                    datetime.format(&pat("[year]-[month]-[day] [hour]:[minute]:[second]"))
                }
            },

            Smart::Custom(DisplayPattern(_, format)) => match self {
                Self::Date(date) => date.format(&format),
                Self::Time(time) => time.format(&format),
                Self::Datetime(datetime) => datetime.format(&format),
            },
        };
        result.map(EcoString::from).map_err(format_time_format_error)
    }

    /// The year if it was specified, or `{none}` for times without a date.
    #[func(since = "0.5.0")]
    pub fn year(&self) -> Option<i32> {
        match self {
            Self::Date(date) => Some(date.year()),
            Self::Time(_) => None,
            Self::Datetime(datetime) => Some(datetime.year()),
        }
    }

    /// The month if it was specified, or `{none}` for times without a date.
    #[func(since = "0.5.0")]
    pub fn month(&self) -> Option<u8> {
        match self {
            Self::Date(date) => Some(date.month().into()),
            Self::Time(_) => None,
            Self::Datetime(datetime) => Some(datetime.month().into()),
        }
    }

    /// The weekday (counting Monday as 1) or `{none}` for times without a date.
    #[func(since = "0.5.0")]
    pub fn weekday(&self) -> Option<u8> {
        match self {
            Self::Date(date) => Some(date.weekday().number_from_monday()),
            Self::Time(_) => None,
            Self::Datetime(datetime) => Some(datetime.weekday().number_from_monday()),
        }
    }

    /// The day if it was specified, or `{none}` for times without a date.
    #[func(since = "0.5.0")]
    pub fn day(&self) -> Option<u8> {
        match self {
            Self::Date(date) => Some(date.day()),
            Self::Time(_) => None,
            Self::Datetime(datetime) => Some(datetime.day()),
        }
    }

    /// The hour if it was specified, or `{none}` for dates without a time.
    #[func(since = "0.5.0")]
    pub fn hour(&self) -> Option<u8> {
        match self {
            Self::Date(_) => None,
            Self::Time(time) => Some(time.hour()),
            Self::Datetime(datetime) => Some(datetime.hour()),
        }
    }

    /// The minute if it was specified, or `{none}` for dates without a time.
    #[func(since = "0.5.0")]
    pub fn minute(&self) -> Option<u8> {
        match self {
            Self::Date(_) => None,
            Self::Time(time) => Some(time.minute()),
            Self::Datetime(datetime) => Some(datetime.minute()),
        }
    }

    /// The second if it was specified, or `{none}` for dates without a time.
    #[func(since = "0.5.0")]
    pub fn second(&self) -> Option<u8> {
        match self {
            Self::Date(_) => None,
            Self::Time(time) => Some(time.second()),
            Self::Datetime(datetime) => Some(datetime.second()),
        }
    }

    /// The ordinal (day of the year), or `{none}` for times without a date.
    #[func(since = "0.5.0")]
    pub fn ordinal(&self) -> Option<u16> {
        match self {
            Self::Datetime(datetime) => Some(datetime.ordinal()),
            Self::Date(date) => Some(date.ordinal()),
            Self::Time(_) => None,
        }
    }
}

impl Repr for Datetime {
    fn repr(&self) -> EcoString {
        let year = self.year().map(|y| eco_format!("year: {}", (y as i64).repr()));
        let month = self.month().map(|m| eco_format!("month: {}", (m as i64).repr()));
        let day = self.day().map(|d| eco_format!("day: {}", (d as i64).repr()));
        let hour = self.hour().map(|h| eco_format!("hour: {}", (h as i64).repr()));
        let minute = self.minute().map(|m| eco_format!("minute: {}", (m as i64).repr()));
        let second = self.second().map(|s| eco_format!("second: {}", (s as i64).repr()));
        let filtered = [year, month, day, hour, minute, second]
            .into_iter()
            .flatten()
            .collect::<EcoVec<_>>();

        eco_format!("datetime{}", &repr::pretty_array_like(&filtered, false))
    }
}

impl PartialOrd for Datetime {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Datetime(a), Self::Datetime(b)) => a.partial_cmp(b),
            (Self::Date(a), Self::Date(b)) => a.partial_cmp(b),
            (Self::Time(a), Self::Time(b)) => a.partial_cmp(b),
            _ => None,
        }
    }
}

impl Add<Duration> for Datetime {
    type Output = Self;

    fn add(self, rhs: Duration) -> Self::Output {
        let rhs: time::Duration = rhs.into();
        match self {
            Self::Datetime(datetime) => Self::Datetime(datetime + rhs),
            Self::Date(date) => {
                use time::Time;
                match PrimitiveDateTime::new(date, Time::MIDNIGHT) + rhs {
                    dt if dt.time() == Time::MIDNIGHT => Self::Date(dt.date()),
                    dt => Self::Datetime(dt),
                }
            }
            Self::Time(time) => Self::Time(time + rhs),
        }
    }
}

impl Sub<Duration> for Datetime {
    type Output = Self;

    fn sub(self, rhs: Duration) -> Self::Output {
        let rhs: time::Duration = rhs.into();
        match self {
            Self::Datetime(datetime) => Self::Datetime(datetime - rhs),
            Self::Date(date) => {
                use time::Time;
                match PrimitiveDateTime::new(date, Time::MIDNIGHT) - rhs {
                    dt if dt.time() == Time::MIDNIGHT => Self::Date(dt.date()),
                    dt => Self::Datetime(dt),
                }
            }
            Self::Time(time) => Self::Time(time - rhs),
        }
    }
}

impl Sub for Datetime {
    type Output = StrResult<Duration>;

    fn sub(self, rhs: Self) -> Self::Output {
        match (self, rhs) {
            (Self::Datetime(a), Self::Datetime(b)) => Ok((a - b).into()),
            (Self::Date(a), Self::Date(b)) => Ok((a - b).into()),
            (Self::Time(a), Self::Time(b)) => Ok((a - b).into()),
            (a, b) => bail!("cannot subtract {} from {}", b.kind(), a.kind()),
        }
    }
}

/// A format in which a datetime can be displayed.
pub struct DisplayPattern(Str, format_description::OwnedFormatItem);

cast! {
    DisplayPattern,
    self => self.0.into_value(),
    v: Str => {
        let item = format_description::parse_owned::<2>(&v)
            .map_err(format_time_invalid_format_description_error)?;
        Self(v, item)
    }
}

cast! {
    Month,
    v: u8 => Self::try_from(v).map_err(|_| "month is invalid")?
}

/// Format the `Format` error of the time crate in an appropriate way.
fn format_time_format_error(error: Format) -> EcoString {
    match error {
        Format::InvalidComponent(name) => eco_format!("invalid component '{name}'"),
        Format::InsufficientTypeInformation { .. } => {
            "failed to format datetime (insufficient information)".into()
        }
        err => eco_format!("failed to format datetime in the requested format ({err})"),
    }
}

/// Format the `InvalidFormatDescription` error of the time crate in an
/// appropriate way.
fn format_time_invalid_format_description_error(
    error: InvalidFormatDescription,
) -> EcoString {
    match error {
        InvalidFormatDescription::UnclosedOpeningBracket { index, .. } => {
            eco_format!("missing closing bracket for bracket at index {index}")
        }
        InvalidFormatDescription::InvalidComponentName { name, index, .. } => {
            eco_format!("invalid component name '{name}' at index {index}")
        }
        InvalidFormatDescription::InvalidModifier { value, index, .. } => {
            eco_format!("invalid modifier '{value}' at index {index}")
        }
        InvalidFormatDescription::Expected { what, index, .. } => {
            eco_format!("expected {what} at index {index}")
        }
        InvalidFormatDescription::MissingComponentName { index, .. } => {
            eco_format!("expected component name at index {index}")
        }
        InvalidFormatDescription::MissingRequiredModifier { name, index, .. } => {
            eco_format!("missing required modifier {name} for component at index {index}")
        }
        InvalidFormatDescription::NotSupported { context, what, index, .. } => {
            eco_format!("{what} is not supported in {context} at index {index}")
        }
        err => eco_format!("failed to parse datetime format ({err})"),
    }
}

/// A duration which automatically converts integer values into hours.
pub struct TodayOffset(Duration);

cast! {
    TodayOffset,
    self => self.0.into_value(),
    v: Duration => Self(v),
    hours: i64 => Self(time::Duration::hours(hours).into()),
}

/// A preset for displaying a date.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Cast)]
pub enum DateStyle {
    Short,
    Medium,
    Long,
    Full,
}

/// How to show a weekday.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Cast)]
pub enum WeekdayWidth {
    Long,
    Short,
}

/// How to show a day.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Cast)]
pub enum DayWidth {
    Numeric,
    TwoDigit,
    Ordinal,
}

/// How to show a month.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Cast)]
pub enum MonthWidth {
    Long,
    Short,
    Numeric,
    TwoDigit,
}

/// How to show a year.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Cast)]
pub enum YearWidth {
    Full,
    TwoDigit,
}

/// Names and layout rules of one language. To add a language, add an entry to
/// `LOCALES`; the first entry (English) is the fallback.
struct Locale {
    code: &'static str,
    months: [&'static str; 12],
    months_short: [&'static str; 12],
    weekdays: [&'static str; 7],
    weekdays_short: [&'static str; 7],
    /// Separator between numeric parts.
    numeric_sep: &'static str,
    /// Whether a day is followed by a period (unless the month is numeric).
    day_dot: bool,
    /// The ordinal form of a number.
    ordinal: fn(i64) -> EcoString,
}

static LOCALES: [Locale; 2] = [
    Locale {
        code: "en",
        months: [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
        months_short: [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
            "Dec",
        ],
        weekdays: [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ],
        weekdays_short: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        numeric_sep: "/",
        day_dot: false,
        ordinal: |n| {
            let suffix = match (n.unsigned_abs() % 100, n.unsigned_abs() % 10) {
                (11..=13, _) => "th",
                (_, 1) => "st",
                (_, 2) => "nd",
                (_, 3) => "rd",
                _ => "th",
            };
            eco_format!("{n}{suffix}")
        },
    },
    Locale {
        code: "de",
        months: [
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ],
        months_short: [
            "Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.",
            "Okt.", "Nov.", "Dez.",
        ],
        weekdays: [
            "Montag",
            "Dienstag",
            "Mittwoch",
            "Donnerstag",
            "Freitag",
            "Samstag",
            "Sonntag",
        ],
        weekdays_short: ["Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa.", "So."],
        numeric_sep: ".",
        day_dot: true,
        ordinal: |n| eco_format!("{n}."),
    },
];

impl Locale {
    /// The locale for `lang`, else the text language in context, else English.
    fn resolve(lang: Option<Lang>, context: Tracked<Context>) -> &'static Locale {
        let lang = lang
            .or_else(|| context.styles().ok().map(|styles| styles.get(TextElem::lang)));
        lang.and_then(|l| LOCALES.iter().find(|x| x.code == l.as_str()))
            .unwrap_or(&LOCALES[0])
    }

    fn format(
        &self,
        date: time::Date,
        weekday: Option<WeekdayWidth>,
        day: Option<DayWidth>,
        month: Option<MonthWidth>,
        year: Option<YearWidth>,
    ) -> EcoString {
        let numeric_month =
            matches!(month, Some(MonthWidth::Numeric | MonthWidth::TwoDigit));
        let m = date.month() as usize - 1;
        let mut parts: Vec<EcoString> = vec![];
        if let Some(day) = day {
            let d = date.day();
            let mut s = match day {
                DayWidth::Numeric => eco_format!("{d}"),
                DayWidth::TwoDigit => eco_format!("{d:02}"),
                DayWidth::Ordinal if self.day_dot => eco_format!("{d}"),
                DayWidth::Ordinal => (self.ordinal)(d as i64),
            };
            if self.day_dot && !numeric_month {
                s.push('.');
            }
            parts.push(s);
        }
        match month {
            Some(MonthWidth::Long) => parts.push(self.months[m].into()),
            Some(MonthWidth::Short) => parts.push(self.months_short[m].into()),
            Some(MonthWidth::Numeric) => parts.push(eco_format!("{}", m + 1)),
            Some(MonthWidth::TwoDigit) => parts.push(eco_format!("{:02}", m + 1)),
            None => {}
        }
        match year {
            Some(YearWidth::Full) => parts.push(eco_format!("{}", date.year())),
            Some(YearWidth::TwoDigit) => {
                parts.push(eco_format!("{:02}", date.year().rem_euclid(100)));
            }
            None => {}
        }
        let sep = if numeric_month { self.numeric_sep } else { " " };
        let body = parts.join(sep);
        let w = date.weekday().number_from_monday() as usize - 1;
        let name = match weekday {
            Some(WeekdayWidth::Long) => self.weekdays[w],
            Some(WeekdayWidth::Short) => self.weekdays_short[w],
            None => return body.into(),
        };
        if body.is_empty() { name.into() } else { eco_format!("{name}, {body}") }
    }
}

/// The ordinal form of `n` in the language `lang` (else context, else English).
pub fn ordinal(n: i64, lang: Option<Lang>, context: Tracked<Context>) -> EcoString {
    (Locale::resolve(lang, context).ordinal)(n)
}
