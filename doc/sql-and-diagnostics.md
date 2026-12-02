# Milestone 5 — SQL and execution diagnostics

## Run the fixture

```sh
cargo run --quiet -- run --query fixtures/demo/query.sql --catalog fixtures/demo/catalog.tsv
cargo run --quiet -- explain --query fixtures/demo/query.sql --catalog fixtures/demo/catalog.tsv --planner written
cargo run --quiet -- analyze --query fixtures/demo/query.sql --catalog fixtures/demo/catalog.tsv --planner dp
```

- `run` writes result rows as CSV.
- `explain` prints the chosen order, estimated rows and costs, and planning time.
- `analyze` executes the chosen plan and adds measured rows, operator times, hash join build and probe counts, and total execution time.

The planner defaults to `dp`. Set `--planner greedy` or `--planner written` to change it. The three SQL planner modes use the same hash joins, cost model, and filter pushdown so their join orders can be compared. The original `demo` commands still provide the written-order reference and the earlier milestone demos.

A query file can also start with `EXPLAIN SELECT` or `EXPLAIN ANALYZE SELECT`. Pass it to `run` to use the mode in the file. If you also select an explicit CLI diagnostic mode, it must agree with the SQL prefix.

## Catalog input

The manifest is UTF-8 text with one table per line. Separate the table name, CSV path, and ordered `column:type` entries with tabs. Relative CSV paths resolve from the manifest directory. Blank lines and lines starting with `#` are ignored. The CSV header must match the declared column names and order.

```text
patients	patients.csv	id:int64	name:text
doctors	doctors.csv	id:int64	specialty:text
```

Supported types are signed 64-bit integers (`int64`) and UTF-8 strings (`text`). Text fields can contain spaces and commas, following the [CSV rules](data-and-csv.md).

## SQL supported

The parser accepts one `SELECT` with a comma-separated list of column references, one `FROM` source, optional `JOIN` or `INNER JOIN … ON column = column` clauses, and an optional `WHERE` with column-to-literal equality predicates connected by `AND`. Table aliases can appear with or without `AS`. Unqualified columns must resolve to exactly one source in scope. Keywords are case-insensitive, and unquoted ASCII identifiers are matched to schema names and aliases with exact case.

Literals are signed integers or single-quoted strings with doubled single quotes for escapes. A trailing semicolon and `--` line comments are accepted. The subset excludes `NULL`, outer and Cartesian joins, wildcards, expressions, grouping, and ordering. Invalid syntax reports a byte offset. The binder checks qualified names, key types, and the connectivity of the join edges before gathering statistics.

## From SQL to measurements

| Module | Responsibility |
|---|---|
| [catalog_file.rs](../src/catalog_file.rs) | Parse manifest rows, declare schemas, and load the CSV catalog. |
| [sql.rs](../src/sql.rs) | Tokenize and parse one statement into the existing Rust `Query` representation. |
| [diagnostics.rs](../src/diagnostics.rs) | Prepare a reusable physical plan with a row estimate for each operator. |
| [executor.rs](../src/executor.rs) | Execute the same plan with optional profiling, recording output rows and elapsed time as each operator finishes. |

`PreparedQuery` borrows the loaded tables and bound query literals. Estimates and measurements are emitted in the same child-before-parent order, so each pair refers to the same operator. A scan's estimate is the base row count. A filter uses its estimated filtered count, a join uses the selected subset's estimate, and projection keeps its child's row estimate.

Planning time covers binding, statistics, order selection, and preparing the plan estimates. Execution time covers executor work and constructing the result. File loading, SQL parsing, and output formatting are outside both timers. Each operator's elapsed time includes child execution, so the individual times must not be added together.

## Reproduce the uniform and skewed runs

```sh
python3 scripts/generate_doctor_data.py target/doctor-data --seed 42
cargo build --release --locked
for distribution in uniform skewed; do
  for planner in written greedy dp; do
    target/release/sql-join-optimizer analyze \
      --query fixtures/demo/query.sql \
      --catalog "target/doctor-data/$distribution/catalog.tsv" \
      --planner "$planner"
  done
done
```

Use a new output directory when rerunning the generator. Each dataset has 100,000 appointments, 20,000 patients, and 1,000 doctors spread across 100 specialties. The ten cardiologists receive 1,000 appointments in the uniform data and 40,000 in the skewed data. The seed controls appointment ordering and patient assignment.

| Dataset | Estimated and actual filtered doctors | Estimated doctor-join rows | Actual doctor-join rows | Actual first-join rows in written order |
|---|---:|---:|---:|---:|
| Uniform | 10 and 10 | 1,000 | 1,000 | 100,000 |
| Skewed | 10 and 10 | 1,000 | 40,000 | 100,000 |

For this data, both optimized planners join filtered doctors before patients. The skewed run first diverges at the doctor join because the estimate assumes appointments are spread uniformly across doctor keys. Written order and DP returned identical result multisets within each dataset. This walkthrough covers the three-table example. The [four-table benchmark](benchmark.md) compares every legal order with repeated timing and peak memory measurements.
