--- datetime-constructor-empty eval ---
// Error: 2-12 at least one of date or time must be fully specified
// Hint: 2-12 add the `hour`, `minute`, and `second` arguments to get a valid time
// Hint: 2-12 add the `year`, `month`, and `day` arguments to get a valid date
#datetime()

--- datetime-constructor-time-invalid eval ---
// Error: 2-42 time is invalid
#datetime(hour: 25, minute: 0, second: 0)

--- datetime-constructor-date-invalid eval ---
// Error: 2-41 date is invalid
#datetime(year: 2000, month: 2, day: 30)

--- datetime-display eval ---
// Test displaying of dates.
#test(datetime(year: 2023, month: 4, day: 29).display(), "2023-04-29")
#test(datetime(year: 2023, month: 4, day: 29).display("[year]"), "2023")
#test(
  datetime(year: 2023, month: 4, day: 29)
    .display("[year repr:last_two]"),
  "23",
)
#test(
  datetime(year: 2023, month: 4, day: 29)
    .display("[year] [month repr:long] [day] [week_number] [weekday]"),
  "2023 April 29 17 Saturday",
)

// Test displaying of times
#test(datetime(hour: 14, minute: 26, second: 50).display(), "14:26:50")
#test(datetime(hour: 14, minute: 26, second: 50).display("[hour]"), "14")
#test(
  datetime(hour: 14, minute: 26, second: 50)
    .display("[hour repr:12 padding:none]"),
  "2",
)
#test(
  datetime(hour: 14, minute: 26, second: 50)
    .display("[hour], [minute], [second]"), "14, 26, 50",
)

// Test displaying of datetimes
#test(
  datetime(year: 2023, month: 4, day: 29, hour: 14, minute: 26, second: 50).display(),
  "2023-04-29 14:26:50",
)

// Test getting the year/month/day etc. of a datetime
#let d = datetime(year: 2023, month: 4, day: 29, hour: 14, minute: 26, second: 50)
#test(d.year(), 2023)
#test(d.month(), 4)
#test(d.weekday(), 6)
#test(d.day(), 29)
#test(d.hour(), 14)
#test(d.minute(), 26)
#test(d.second(), 50)

#let e = datetime(year: 2023, month: 4, day: 29)
#test(e.hour(), none)
#test(e.minute(), none)
#test(e.second(), none)

// Test today
#test(datetime.today().display(), "1970-01-01")
#test(datetime.today(offset: auto).display(), "1970-01-01")
#test(datetime.today(offset: 2).display(), "1970-01-01")
#test(datetime.today(offset: 14).display(), "1970-01-02")
#test(datetime.today(offset: -14).display(), "1969-12-31")
#test(datetime.today(offset: duration(hours: 5, minutes: 45)).display(), "1970-01-01")

--- datetime-ordinal eval ---
// Test date methods.
#test(datetime(day: 1, month: 1, year: 2000).ordinal(), 1);
#test(datetime(day: 1, month: 3, year: 2000).ordinal(), 31 + 29 + 1);
#test(datetime(day: 31, month: 12, year: 2000).ordinal(), 366);
#test(datetime(day: 1, month: 3, year: 2001).ordinal(), 31 + 28 + 1);
#test(datetime(day: 31, month: 12, year: 2001).ordinal(), 365);

--- datetime-incomplete-time-1 eval ---
// Error: 2-34 time is incomplete
// Hint: 2-34 add the `hour` argument to get a valid time
#datetime(minute: 14, second: 30)

--- datetime-incomplete-time-2 eval ---
// Error: 2-20 time is incomplete
// Hint: 2-20 add the `minute` and `second` arguments to get a valid time
#datetime(hour: 14)

--- datetime-incomplete-date-1 eval ---
// Error: 2-31 date is incomplete
// Hint: 2-31 add the `month` argument to get a valid date
#datetime(year: 2014, day: 30)

--- datetime-incomplete-date-2 eval ---
// Error: 2-20 date is incomplete
// Hint: 2-20 add the `year` and `day` arguments to get a valid date
#datetime(month: 5)

--- datetime-today-offset-invalid-1 eval ---
// Error: 2-28 unable to get the current date
#datetime.today(offset: 24)

--- datetime-today-offset-invalid-2 eval ---
// Error: 2-44 unable to get the current date
#datetime.today(offset: duration(days: -2))

--- datetime-display-missing-closing-bracket eval ---
// Error: 27-34 missing closing bracket for bracket at index 0
#datetime.today().display("[year")

--- datetime-display-invalid-component eval ---
// Error: 27-38 invalid component name 'nothing' at index 1
#datetime.today().display("[nothing]")

--- datetime-display-invalid-modifier eval ---
// Error: 27-50 invalid modifier 'wrong' at index 6
#datetime.today().display("[year wrong:last_two]")

--- datetime-display-expected-component eval ---
// Error: 27-33 expected component name at index 2
#datetime.today().display("  []")

--- datetime-display-insufficient-information eval ---
// Error: 2-36 failed to format datetime (insufficient information)
#datetime.today().display("[hour]")

--- datetime-constructor-string eval ---
#test(datetime("2026-12-04"), datetime(year: 2026, month: 12, day: 4))
#test(datetime("14:30"), datetime(hour: 14, minute: 30, second: 0))
#test(datetime("14:30:15"), datetime(hour: 14, minute: 30, second: 15))
#test(
  datetime("2026-12-04T14:30"),
  datetime(year: 2026, month: 12, day: 4, hour: 14, minute: 30, second: 0),
)
#test(datetime("2026-12-04 14:30:15").second(), 15)

--- datetime-constructor-string-invalid eval ---
// Error: 2-24 invalid datetime: `2026-13-04`
// Hint: 2-24 use a date like `2026-12-04`, a time like `14:30` or `14:30:15`, or both, as in `2026-12-04T14:30`
#datetime("2026-13-04")

--- datetime-constructor-string-and-components eval ---
// Error: 2-33 a datetime string cannot be combined with single components
#datetime("2026-12-04", year: 1)

--- datetime-display-style eval ---
#let d = datetime(year: 2026, month: 12, day: 6)
#test(d.display(style: "short"), "06/12/2026")
#test(d.display(style: "medium"), "6 Dec 2026")
#test(d.display(style: "long"), "6th December 2026")
#test(d.display(style: "full"), "Sunday, 6th December 2026")
#test(d.display(style: "short", lang: "de"), "06.12.2026")
#test(d.display(style: "medium", lang: "de"), "6. Dez. 2026")
#test(d.display(style: "long", lang: "de"), "6. Dezember 2026")
#test(d.display(style: "full", lang: "de"), "Sonntag, 6. Dezember 2026")

--- datetime-display-parts eval ---
#let d = datetime(year: 2026, month: 12, day: 6)
#test(d.display(day: auto, month: "long", year: auto), "6 December 2026")
#test(d.display(weekday: "short", day: auto, month: "short"), "Sun, 6 Dec")
#test(d.display(day: "ordinal", month: "short"), "6th Dec")
#test(d.display(day: auto, month: "numeric", year: auto), "6/12/2026")
#test(d.display(day: auto, month: "long", year: auto, lang: "de"), "6. Dezember 2026")
#test(d.display(weekday: "short", day: auto, month: "short", year: auto, lang: "de"), "So., 6. Dez. 2026")
#test(d.display(day: auto, month: "numeric", year: auto, lang: "de"), "6.12.2026")
#test(d.display(day: "ordinal", month: "short", lang: "de"), "6. Dez.")
#test(d.display(day: "two-digit", month: "two-digit", year: "two-digit"), "06/12/26")

--- datetime-display-lang-context paged empty ---
#let d = datetime(year: 2026, month: 12, day: 6)
#set text(lang: "de")
#context test(d.display(style: "long"), "6. Dezember 2026")
#context test(d.display(style: "long", lang: "en"), "6th December 2026")
#test(datetime(year: 2026, month: 12, day: 6).display(), "2026-12-06")
#set text(lang: "xx")
#context test(d.display(style: "long"), "6th December 2026")

--- datetime-display-pattern-and-style eval ---
// Error: 2-74 cannot combine a pattern with `style` or date parts
#datetime(year: 2026, month: 12, day: 6).display("[year]", style: "long")

--- datetime-display-style-and-parts eval ---
// Error: 2-75 cannot combine `style` with date parts, a style picks the parts itself
#datetime(year: 2026, month: 12, day: 6).display(style: "long", day: auto)

--- datetime-display-time-only eval ---
// Error: 2-64 cannot display a date: the datetime has no date
#datetime(hour: 1, minute: 2, second: 3).display(style: "long")
