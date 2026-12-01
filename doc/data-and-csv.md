# Data model and CSV loading

## Objects and invariants

| Object | Representation and contract |
|---|---|
| `DataType` | `Int64` or `Text`. Used in schema declarations and type errors. |
| `Value` | `Int64(i64)` or owned UTF-8 `Text(String)`. Equality and hashing use the variant and its contents. |
| `Column` | Column name and declared type. Column order determines cell positions. |
| `Schema` | `Schema::new` checks that there is at least one column and that every name is nonempty and unique. `columns()` gives a read-only slice. |
| `Table` | One schema and a vector of rows, each a `Vec<Value>`. `Table::new` checks every row's width and cell types. `schema()` and `rows()` provide immutable access. Zero rows are valid. |
| `Catalog` | Map from table names to owned tables. `insert` rejects a duplicate name before changing the stored entry. `table` returns a borrowed table or `UnknownTable`. |

The catalog imposes no uniqueness or foreign-key constraint on cell values. The same table can be scanned under multiple query aliases. Identifier comparisons are case-sensitive.

## CSV contract

`load_csv(path, schema)` returns a validated `Table`. The header is required and must match the schema's column names in order. A header-only file represents an empty table. Data records must have exactly one field per column.

- Input uses UTF-8 and comma separators. An optional leading UTF-8 BOM is accepted.
- Fields may be double-quoted. Quoted fields can include commas, newlines, and a literal double quote encoded as two quotes.
- Record boundaries accept LF, CRLF, or CR. Quoted text preserves the original newline bytes. A final record can end at EOF.
- Header names and field contents preserve whitespace. Text fields may be empty. Integers use Rust's signed `i64` parsing, with overflow, surrounding whitespace, and empty values rejected.
- Each blank physical record outside a quoted field is interpreted as one empty field. Trailing separators introduce empty fields.

## Loader internals

The loader reads the file into a byte buffer and creates a `Records` cursor over the unconsumed suffix. `next_record` reads each field, validates it as UTF-8, and consumes the next separator. `unquoted_field` scans to a delimiter and rejects embedded quotes. `quoted_field` handles escaped quote pairs and only succeeds at a closing quote. After a closing quote, the cursor accepts a comma, line ending, or EOF.

`consume_newline` increments the physical line counter once for each LF, CRLF, or CR. It also handles line endings inside quoted fields. Before reading a record, the loader snapshots its starting line. It checks the decoded header, checks each record's width, then converts each field according to the schema. No catalog mutation occurs as part of loading.

Parsing is linear in the file size. While loading, the raw file buffer and typed rows coexist, along with the current record's decoded fields. The byte buffer is released on return.

## Error objects

`EngineError::Io` contains the path and underlying I/O error. `EngineError::Csv` includes the path, the 1-based physical line where the affected record starts, and a `CsvProblem` identifying a missing or mismatched header, invalid quoting, invalid UTF-8, wrong width, or invalid integer. The UTF-8 error includes the field number and the integer error includes the column name and offending value.

Direct construction through `Schema::new` and `Table::new` uses `InvalidSchema`, `RowWidth`, or `RowType`. In-memory row numbers are 1-based positions in the supplied row vector.
