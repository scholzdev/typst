# typst-data

Data sources for Typst's `sqlite`, `parquet` and `priel` functions. Each
source takes bytes, never paths, so Typst reads files through its `World`, and
returns a table that knows nothing of Typst.

| Feature   | Adds                                   | Cost                   |
|-----------|----------------------------------------|------------------------|
| `sqlite`  | read-only SQL queries on SQLite files  | compiles SQLite from C |
| `parquet` | reading Apache Parquet files           | the `parquet` crate    |
| `priel`   | queries in the priel pipeline language | needs priel, see below |

The CLI turns on `sqlite` and `parquet` by default. CSV files with typed
columns need no feature.

## priel

priel is an analytical query engine with its own pipeline language. It is
not published, so Cargo cannot fetch it. To keep builds working on machines
without it, typst-data depends on a stand-in crate of the same name in
`priel/`, which has none of priel's API. With the stand-in, the `priel`
feature builds, but leaves the engine out (Cargo prints a warning) and Typst
defines no `priel` function. This is what `cargo build --all-features` gets.

To build the engine, patch the stand-in with a priel checkout.
`priel/cargo.sh` does that: it takes the checkout and then the usual cargo
arguments.

```sh
# The CLI with the `priel` function.
crates/typst-data/priel/cargo.sh ~/priel build -p typst-cli --features priel

# typst-data's tests of the engine.
crates/typst-data/priel/cargo.sh ~/priel test -p typst-data --features priel,parquet

# The test suite's `priel` tests, which are skipped without the engine.
crates/typst-data/priel/cargo.sh ~/priel test -p typst-tests --test tests \
  --features typst-library/priel -- priel
```

priel needs newer versions of some packages than Typst's `Cargo.lock` pins
(among them `libm`, which Typst's layout uses), so the script first updates
those. Builds with priel thus differ slightly from the others, and
`Cargo.lock` lists priel and its dependencies afterwards. Run
`git checkout Cargo.lock` before committing.

typst-data reads files for priel itself: priel's `load` only reads from
paths. Its CSV reader follows the rules priel documents for guessing
delimiters, headers and column types, and `load` also takes Parquet files.
priel's table files cannot be read yet. Both would go away if priel could
load a CSV or table file from bytes.
