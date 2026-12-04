//! Queries in the priel pipeline language.
//!
//! priel reads the files that `load` names from disk. Here, the caller reads
//! them instead, so that Typst can serve them from its `World`: [`run`]
//! hands each path to a callback and loads the bytes it returns as a CSV or
//! (with the `parquet` feature) Parquet file.

use std::ops::Range;

/// Whether this build runs queries. Without the real priel (see the crate's
/// README), [`run`] fails on every program.
pub const ENABLED: bool = cfg!(priel);

/// What a program produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    /// The result of the program's last query.
    pub table: crate::Table,
    /// Warnings about the program, which still ran.
    pub warnings: Vec<Diagnostic>,
}

/// An error or warning about a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    /// The bytes of the program it is about.
    pub span: Range<usize>,
    /// What is wrong at `span`.
    pub label: String,
    /// How to fix it.
    pub help: Option<String>,
}

/// Why a program failed.
#[derive(Debug, Clone, PartialEq)]
pub enum Error<E> {
    /// The program is wrong.
    Program(Vec<Diagnostic>),
    /// The callback could not read the file at `span`.
    Read { span: Range<usize>, error: E },
}

/// Runs the priel program `src` and returns the result of its last query.
///
/// `read` gets the path of every file the program loads and returns its
/// bytes. `save` and `explain` are refused: one would write a file, the
/// other returns a plan rather than rows.
pub fn run<B, E>(
    src: &str,
    read: impl FnMut(&str) -> Result<B, E>,
) -> Result<Output, Error<E>>
where
    B: AsRef<[u8]> + Send + Sync + 'static,
{
    #[cfg(priel)]
    return engine::run(src, read);
    #[cfg(not(priel))]
    {
        // Cargo resolved the stand-in, which has nothing to use.
        use priel as _;
        let _ = read;
        Err(Error::Program(vec![Diagnostic {
            message: "this build has no priel engine".into(),
            span: 0..src.len(),
            label: "cannot run".into(),
            help: None,
        }]))
    }
}

#[cfg(priel)]
mod engine {
    use priel::ast::{Load, OptionValue, Source, Statement};
    use priel::binder::bind;
    use priel::catalog::Catalog;
    use priel::exec::{EngineKind, Parallelism, engine_with};
    use priel::optimizer::optimize;
    use priel::span::Span;
    use priel::storage::{ColumnBuilder, Table};
    use priel::types::{DataType, Field, Schema, Value};

    use super::{Diagnostic, Error, Output};
    use crate::{Cell, Date, csv};

    pub fn run<B, E>(
        src: &str,
        mut read: impl FnMut(&str) -> Result<B, E>,
    ) -> Result<Output, Error<E>>
    where
        B: AsRef<[u8]> + Send + Sync + 'static,
    {
        let program = priel::parse(src).map_err(|errors| {
            Error::Program(errors.into_iter().map(convert).collect())
        })?;
        let fail = |diagnostic| Error::Program(vec![diagnostic]);
        // The vectorized engine runs small tables without compiling them
        // first, and its results do not depend on the number of threads.
        let engine = engine_with(EngineKind::Vec, Parallelism::default())
            .map_err(|e| fail(error(0..0, e, "cannot start the engine", None)))?;
        let mut catalog = Catalog::default();
        let mut output = None;
        let mut warnings = Vec::new();
        for statement in &program.statements {
            let pipeline = match statement {
                Statement::Load(load) => {
                    register(&mut catalog, load, &mut read)?;
                    continue;
                }
                Statement::Query(pipeline) => pipeline,
                Statement::Save(save) => {
                    return Err(fail(error(
                        range(save.span),
                        "cannot save tables in Typst",
                        "`save` writes a file",
                        Some("leave out the `save` statement"),
                    )));
                }
                Statement::Explain { span, .. } => {
                    return Err(fail(error(
                        range(*span),
                        "cannot explain queries in Typst",
                        "`explain` shows a plan instead of rows",
                        Some(
                            "run the query with priel's command line tool to see its plan",
                        ),
                    )));
                }
            };
            if let Source::Load(load) = &pipeline.source {
                register(&mut catalog, load, &mut read)?;
            }
            let bound =
                bind(&program, pipeline, &catalog).map_err(|d| fail(convert(d)))?;
            warnings.extend(bound.warnings.into_iter().map(convert));
            output = Some(engine.execute(&optimize(&bound.plan)));
        }
        let Some(table) = output else {
            return Err(fail(error(
                0..src.len(),
                "the program has no query",
                "nothing to return",
                Some("add a pipeline like `from sales take 10`"),
            )));
        };
        Ok(Output { table: from_priel(&table), warnings })
    }

    /// Reads the file a `load` names and registers it under its name.
    fn register<B, E>(
        catalog: &mut Catalog,
        load: &Load,
        read: &mut impl FnMut(&str) -> Result<B, E>,
    ) -> Result<(), Error<E>>
    where
        B: AsRef<[u8]> + Send + Sync + 'static,
    {
        let fail = |diagnostic| Error::Program(vec![diagnostic]);
        let options = csv_options(load).map_err(fail)?;
        let bytes = read(&load.path)
            .map_err(|error| Error::Read { span: range(load.path_span), error })?;
        let cannot = |label: &str, help: Option<&str>| {
            fail(error(
                range(load.path_span),
                format!("cannot load `{}`", load.path),
                label,
                help,
            ))
        };
        let format = match bytes.as_ref() {
            [b'P', b'R', b'I', b'E', b'L', b'T', b'A', b'B', ..] => "priel table",
            [b'P', b'A', b'R', b'1', ..] => "Parquet",
            _ => "CSV",
        };
        if format != "CSV" && options != csv::Options::default() {
            return Err(cannot(
                &format!("a {format} file takes no options"),
                Some("options are for CSV files"),
            ));
        }
        let table = match format {
            "priel table" => {
                return Err(cannot(
                    "Typst cannot read priel table files yet",
                    Some("load the CSV file the table was saved from"),
                ));
            }
            #[cfg(feature = "parquet")]
            "Parquet" => crate::parquet::read(bytes),
            #[cfg(not(feature = "parquet"))]
            "Parquet" => {
                return Err(cannot("this build cannot read Parquet files", None));
            }
            _ => csv::read(bytes.as_ref(), options),
        }
        .map_err(|e| cannot(&e, None))?;
        let table = to_priel(table, &load.name.name).map_err(|e| cannot(&e, None))?;
        catalog.insert(&load.name.name, table);
        Ok(())
    }

    /// The options of `load "file.csv" (header = false, delimiter = ";")`,
    /// with priel's rules.
    fn csv_options(load: &Load) -> Result<csv::Options, Diagnostic> {
        let mut options = csv::Options::default();
        for (i, option) in load.options.iter().enumerate() {
            let name = option.name.name.as_str();
            let at_name = range(option.name.span);
            if load.options[..i].iter().any(|o| o.name.name == name) {
                return Err(error(
                    at_name,
                    format!("option `{name}` is given twice"),
                    "given twice",
                    None,
                ));
            }
            let wrong = |expected: &str, help: Option<&str>| {
                error(
                    range(option.value_span),
                    format!("option `{name}` takes {expected}"),
                    format!("not {expected}"),
                    help,
                )
            };
            match (name, &option.value) {
                ("header", OptionValue::Bool(header)) => options.header = Some(*header),
                ("header", _) => return Err(wrong("`true` or `false`", None)),
                ("delimiter", OptionValue::Str(text)) => match text.as_bytes() {
                    &[b] if b.is_ascii() && !matches!(b, b'"' | b'\n' | b'\r') => {
                        options.delimiter = Some(b)
                    }
                    _ => {
                        return Err(wrong(
                            "one character",
                            Some(
                                "the delimiter is one ASCII character other than a quote \
                                 or a line break, like `\";\"` or `\"\\t\"`",
                            ),
                        ));
                    }
                },
                ("delimiter", _) => return Err(wrong("one character", None)),
                _ => {
                    return Err(error(
                        at_name,
                        format!("unknown option `{name}`"),
                        "unknown option",
                        Some(
                            "`load` knows `header = true/false` and `delimiter = \";\"`",
                        ),
                    ));
                }
            }
        }
        Ok(options)
    }

    /// Turns a table into a priel table whose columns belong to `name`, so
    /// that `name.column` refers to them.
    fn to_priel(table: crate::Table, name: &str) -> Result<Table, String> {
        let crate::Table { columns, rows } = table;
        let mut fields = Vec::with_capacity(columns.len());
        let mut builders = Vec::with_capacity(columns.len());
        for (c, column) in columns.into_iter().enumerate() {
            let ty = column_type(rows.iter().map(|row| &row[c])).map_err(|kind| {
                format!("column `{column}` holds {kind}, which priel lacks")
            })?;
            let mut builder = ColumnBuilder::dictionary(ty, rows.len());
            for row in &rows {
                builder.push(&value(&row[c], ty));
            }
            fields.push(Field { name: column, table: Some(name.into()), ty });
            builders.push(builder);
        }
        let columns = builders.into_iter().map(ColumnBuilder::finish).collect();
        Ok(Table::new(Schema::new(fields), columns))
    }

    /// The priel type of a column with these cells: theirs if they agree,
    /// `Float64` for a mix of numbers, and else `String`.
    fn column_type<'a>(
        cells: impl Iterator<Item = &'a Cell>,
    ) -> Result<DataType, &'static str> {
        let mut ty = None;
        for cell in cells {
            let own = match cell {
                Cell::Null => continue,
                Cell::Bool(_) => DataType::Bool,
                Cell::Int(_) => DataType::Int64,
                Cell::Float(_) => DataType::Float64,
                Cell::Date(_) => DataType::Date,
                Cell::Str(_) | Cell::Time(_) | Cell::Datetime(..) => DataType::String,
                Cell::Bytes(_) => return Err("bytes"),
            };
            ty = Some(match ty {
                None => own,
                Some(ty) if ty == own => ty,
                Some(ty) if ty.is_numeric() && own.is_numeric() => DataType::Float64,
                Some(_) => DataType::String,
            });
        }
        Ok(ty.unwrap_or(DataType::String))
    }

    fn value(cell: &Cell, ty: DataType) -> Value<'static> {
        match (cell, ty) {
            (Cell::Null, _) => Value::Null,
            (Cell::Bool(v), DataType::Bool) => Value::Bool(*v),
            (Cell::Int(v), DataType::Int64) => Value::Int(*v),
            (Cell::Int(v), DataType::Float64) => Value::Float(*v as f64),
            (Cell::Float(v), DataType::Float64) => Value::Float(*v),
            (Cell::Date(date), DataType::Date) => {
                i32::try_from(date.to_days()).map_or(Value::Null, Value::Date)
            }
            (cell, _) => Value::Str(text(cell).into()),
        }
    }

    /// A cell in a text column.
    fn text(cell: &Cell) -> String {
        let date = |d: &Date| format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
        let time =
            |t: &crate::Time| format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second);
        match cell {
            Cell::Null | Cell::Bytes(_) => String::new(),
            Cell::Bool(v) => v.to_string(),
            Cell::Int(v) => v.to_string(),
            Cell::Float(v) => v.to_string(),
            Cell::Str(v) => v.clone(),
            Cell::Date(d) => date(d),
            Cell::Time(t) => time(t),
            Cell::Datetime(d, t) => format!("{} {}", date(d), time(t)),
        }
    }

    fn from_priel(table: &Table) -> crate::Table {
        let fields = &table.schema.fields;
        // Columns of a join that share a name keep their table's name.
        let columns = fields
            .iter()
            .map(|field| match &field.table {
                Some(table)
                    if fields.iter().filter(|f| f.name == field.name).count() > 1 =>
                {
                    format!("{table}.{}", field.name)
                }
                _ => field.name.clone(),
            })
            .collect();
        let rows = (0..table.rows)
            .map(|i| {
                table
                    .row(i)
                    .into_iter()
                    .map(|value| match value {
                        Value::Null => Cell::Null,
                        Value::Int(v) => Cell::Int(v),
                        Value::Float(v) => Cell::Float(v),
                        Value::Bool(v) => Cell::Bool(v),
                        Value::Str(v) => Cell::Str(v.into_owned()),
                        Value::Date(days) => {
                            Date::from_days(days.into()).map_or(Cell::Null, Cell::Date)
                        }
                    })
                    .collect()
            })
            .collect();
        crate::Table { columns, rows }
    }

    fn range(span: Span) -> std::ops::Range<usize> {
        span.start as usize..span.end as usize
    }

    fn error(
        span: std::ops::Range<usize>,
        message: impl Into<String>,
        label: impl Into<String>,
        help: Option<&str>,
    ) -> Diagnostic {
        Diagnostic {
            message: message.into(),
            span,
            label: label.into(),
            help: help.map(Into::into),
        }
    }

    fn convert(diagnostic: priel::diagnostic::Diagnostic) -> Diagnostic {
        Diagnostic {
            message: diagnostic.message,
            span: range(diagnostic.span),
            label: diagnostic.label,
            help: diagnostic.help,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::{Error, run};
        use crate::{Cell, Date};

        const SALES: &str = "region,product,amount,date\n\
                             North,Tea,120.5,2024-01-15\n\
                             South,Coffee,80,2024-01-20\n\
                             North,Coffee,200,2024-02-03\n";

        fn files(path: &str) -> Result<&'static [u8], String> {
            match path {
                "sales.csv" => Ok(SALES.as_bytes()),
                "regions.csv" => Ok(b"region,manager\nNorth,Ada\nSouth,Grace\n"),
                _ => Err(format!("no file {path}")),
            }
        }

        #[test]
        fn runs_pipelines_over_loaded_files() {
            let src = "load \"sales.csv\"\n\
                       filter amount > 100\n\
                       group region (total = sum(amount), n = count())\n\
                       sort -total";
            let output = run(src, files).unwrap();
            assert_eq!(output.table.columns, ["region", "total", "n"]);
            assert_eq!(
                output.table.rows,
                [[Cell::Str("North".into()), Cell::Float(320.5), Cell::Int(2)]]
            );
        }

        #[test]
        fn returns_the_last_query_and_keeps_dates() {
            let src = "load \"sales.csv\" as s\n\
                       from s take 1\n\
                       from s select date sort -date take 1";
            let output = run(src, files).unwrap();
            let day = Date { year: 2024, month: 2, day: 3 };
            assert_eq!(output.table.rows, [[Cell::Date(day)]]);
        }

        #[test]
        fn joins_tables() {
            let src = "load \"regions.csv\"\n\
                       load \"sales.csv\" join regions on sales.region == regions.region \
                       sort amount";
            let output = run(src, files).unwrap();
            // Columns of both tables named `region` keep their table's name.
            assert_eq!(
                output.table.columns,
                [
                    "sales.region",
                    "product",
                    "amount",
                    "date",
                    "regions.region",
                    "manager"
                ]
            );
            assert_eq!(output.table.rows[0][5], Cell::Str("Grace".into()));
        }

        #[test]
        fn reports_errors_with_spans() {
            let src = "load \"sales.csv\" filter amout > 1";
            let Err(Error::Program(errors)) = run(src, files) else { panic!() };
            assert_eq!(&src[errors[0].span.clone()], "amout");

            let src = "load \"nope.csv\" take 1";
            let Err(Error::Read { span, error }) = run(src, files) else { panic!() };
            assert_eq!(&src[span], "\"nope.csv\"");
            assert_eq!(error, "no file nope.csv");

            let Err(Error::Program(errors)) = run("load \"sales.csv\"", files) else {
                panic!()
            };
            assert_eq!(errors[0].message, "the program has no query");

            let src = "load \"sales.csv\" (sep = \";\") take 1";
            let Err(Error::Program(errors)) = run(src, files) else { panic!() };
            assert_eq!(errors[0].message, "unknown option `sep`");
        }
    }
}
