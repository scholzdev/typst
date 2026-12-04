--- sqlite paged ---
// Test reading rows from an SQLite database.
#set page(width: auto)
#let products = sqlite(
  "/tests/data/shop.sqlite",
  "select name, price, organic from products order by price desc",
)
#table(
  columns: 3,
  [*Product*], [*Price*], [*Organic*],
  ..products.map(p => (p.name, str(p.price), if p.organic == 1 [yes] else [no])).flatten(),
)

--- sqlite-values eval ---
// Test how SQLite values become Typst values.
#let rows = sqlite("/tests/data/shop.sqlite", "select * from products order by id")
#test(rows.len(), 3)
#test(rows.at(0).keys(), ("id", "name", "price", "organic", "photo"))
#test(rows.at(0).id, 1)
#test(rows.at(0).name, "Tea")
#test(rows.at(1).price, 7.25)
#test(type(rows.at(0).photo), bytes)
#test(rows.at(1).photo, none)

--- sqlite-aggregate eval ---
// Test a join with a group.
#let stock = sqlite(
  path("/tests/data/shop.sqlite"),
  "select p.name, sum(s.units) as units from stock s
   join products p on p.id = s.product group by p.name order by units desc",
)
#test(stock, (
  (name: "Cocoa", units: 40),
  (name: "Tea", units: 19),
  (name: "Coffee", units: 3),
))

--- sqlite-bytes eval ---
// Test reading a database from bytes.
#let db = read("/tests/data/shop.sqlite", encoding: none)
#test(sqlite(db, "select count(*) as n from products"), ((n: 3),))

--- sqlite-params eval ---
// Test binding values to the query's parameters.
#let rows = sqlite(
  "/tests/data/shop.sqlite",
  "select ? as flag, ? as day, name from products where price > ? and name != ?",
  params: (true, datetime(year: 2024, month: 1, day: 15), 4.75, "Coffee"),
)
#test(rows, ((flag: 1, day: "2024-01-15", name: "Cocoa"),))

--- sqlite-params-count eval ---
// Error: 36-73 failed to run SQL query (Wrong number of parameters passed to query. Got 0, needed 1)
#sqlite("/tests/data/shop.sqlite", "select * from products where id = ?")

--- sqlite-params-type eval ---
// Error: 56-63 expected none, boolean, integer, float, string, bytes, or datetime, found array
#sqlite("/tests/data/shop.sqlite", "select ?", params: ((1,),))

--- sqlite-bad-query eval ---
// Error: 36-56 failed to run SQL query (no such table: nope)
#sqlite("/tests/data/shop.sqlite", "select * from nope")

--- sqlite-write eval ---
// Error: 36-58 failed to run SQL query (not authorized)
#sqlite("/tests/data/shop.sqlite", "delete from products")

--- sqlite-not-a-database eval ---
// Error: 9-32 failed to read SQLite database (file is not a database in tests/data/sales.csv)
#sqlite("/tests/data/sales.csv", "select 1")

--- sqlite-file-not-found eval ---
// Error: 9-22 file not found (searched at tests/suite/loading/nope.sqlite)
#sqlite("nope.sqlite", "select 1")
