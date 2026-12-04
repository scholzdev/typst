--- parquet paged ---
// Test reading rows from a Parquet file.
#set page(width: auto)
#let sales = parquet("/tests/data/sales.parquet")
#table(
  columns: 4,
  [*Region*], [*Product*], [*Amount*], [*Day*],
  ..sales
    .map(s => (s.region, s.product, str(s.amount), s.day.display()))
    .flatten(),
)

--- parquet-values eval ---
// Test how Parquet values become Typst values.
#let sales = parquet(path("/tests/data/sales.parquet"))
#test(sales.at(0).keys(), ("region", "product", "amount", "day", "sold_at", "paid", "units"))
#test(sales.at(0).amount, 120.5)
#test(sales.at(0).day, datetime(year: 2024, month: 1, day: 15))
#test(sales.at(0).sold_at, datetime(year: 2024, month: 1, day: 15, hour: 9, minute: 30, second: 0))
#test(sales.at(0).paid, true)
#test(sales.at(0).units, 3)
#test(sales.at(1).units, none)

--- parquet-bytes eval ---
// Test reading a Parquet file from bytes.
#test(parquet(read("/tests/data/sales.parquet", encoding: none)).len(), parquet("/tests/data/sales.parquet").len())

--- parquet-invalid eval ---
// Error: 10-33 failed to read Parquet file (Parquet error: Invalid Parquet file. Corrupt footer in tests/data/sales.csv)
#parquet("/tests/data/sales.csv")
