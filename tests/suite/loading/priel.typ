--- priel paged priel ---
// Test a pipeline over a CSV file.
#set page(width: auto)
#let regions = priel(```
load "/tests/data/sales.csv"
filter amount > 100
group region (total = sum(amount), sales = count())
sort -total
```)
#table(
  columns: 3,
  [*Region*], [*Total*], [*Sales*],
  ..regions.map(r => (r.region, str(r.total), str(r.sales))).flatten(),
)

--- priel-values eval priel ---
// Test how priel's values become Typst values.
#let rows = priel("load \"/tests/data/sales.csv\" sort date take 2")
#test(rows.len(), 2)
#test(rows.at(0).keys(), ("region", "product", "amount", "date"))
#test(rows.at(0).date, datetime(year: 2024, month: 1, day: 15))
#test(rows.at(1).amount, 80.0)
#test(type(priel("load \"/tests/data/sales.csv\" group (n = count())").at(0).n), int)

--- priel-relative-path eval priel ---
// Test that paths are relative to the calling file.
#test(priel(`load "../../data/sales.csv" take 1`).at(0).product, "Tea")

--- priel-statements eval priel ---
// Test that loaded tables stay loaded and the last query wins.
#let rows = priel(```
load "/tests/data/sales.csv" as sales
from sales take 1
from sales filter product == "Tea" select region
```)
#test(rows, ((region: "North"), (region: "East"), (region: "South")))

--- priel-join eval priel ---
// Test a join, whose columns of the same name keep their table's name.
#let rows = priel(```
load "/tests/data/regions.csv"
load "/tests/data/sales.csv"
join regions on sales.region == regions.region
sort -amount
take 1
```)
#test(rows.at(0).manager, "Edsger")
#test(rows.at(0).at("sales.region"), "East")
#test(rows.at(0).at("regions.region"), "East")

--- priel-parquet eval priel ---
// Test loading a Parquet file.
#let rows = priel(```
load "/tests/data/sales.parquet"
filter paid
select product, units
```)
#test(rows.at(0), (product: "Tea", units: 3))

--- priel-unknown-column eval priel ---
// Error: 3:8-3:13 unknown column `amout`
// Hint: 3:8-3:13 did you mean `amount`?
#priel(```
load "/tests/data/sales.csv"
filter amout > 100
```)

--- priel-escaped-string eval priel ---
// Error: 8-57 unknown column `amout`
// Hint: 8-57 no such column (in line 1, column 37 of the program)
// Hint: 8-57 did you mean `amount`?
#priel("load \"/tests/data/sales.csv\" filter amout > 1")

--- priel-file-not-found eval priel ---
// Error: 2:6-2:16 file not found (searched at tests/suite/loading/nope.csv)
#priel(```
load "nope.csv"
take 1
```)

--- priel-save eval priel ---
// Error: 3:1-3:25 cannot save tables in Typst
// Hint: 3:1-3:25 leave out the `save` statement
#priel(```
load "/tests/data/sales.csv" as sales
save sales to "out.ptab"
```)

--- priel-no-query eval priel ---
// Error: 9-37 the program has no query
// Hint: 9-37 add a pipeline like `from sales take 10`
#priel(`load "/tests/data/sales.csv"`)

--- priel-wrong-type eval priel ---
// Error: 8-14 expected string or raw block, found content
#priel([text])
