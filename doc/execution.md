# Written-order execution and CLI

## Entry points

`sql_join_optimizer::execute(&Catalog, &Query)` binds the query and returns a materialized `QueryResult` or an `EngineError`. `QueryResult.columns` holds the unqualified projection labels and `QueryResult.rows` holds the owned projected values. The result remains valid after the input query or catalog is dropped.

`demo::load_catalog(directory)` declares the three fixture schemas, reads their CSV files, and registers them in a catalog. `demo::query()` constructs the appointment query. `demo::run(directory)` combines the two through the public execution entry point.

`execute_with_algorithm` and `demo::run_with_algorithm` return an `ExecutionReport` with result rows and per-join hash statistics. The original entry points run the nested-loop reference.

## Operators and ownership

| Operator | Behavior |
|---|---|
| Scan | Clones the base rows from the table into an owned buffer. |
| Nested-loop inner join | Materializes both children, compares each pair of integer keys, and appends every matching pair as left cells followed by right cells. Child buffers are released when the join returns. |
| Hash inner join | Indexes the smaller input by key and probes it with the other input. Output rows follow the same logical layout as nested loops. See the [hash join walkthrough](hash-join.md). |
| Filter | Keeps rows whose cells equal every bound literal. Uses in-place retention on the owned child buffer. |
| Projection | Iterates owned child rows, clones the selected values into result order, and releases each input row as it is consumed. |

With `L` left rows and `R` right rows, the join checks `L × R` pairs and copies the cells of all emitted pairs. Two left rows and three right rows for a shared key produce six rows. Unmatched rows contribute zero. The loop still visits each left row if the right input is empty. Output memory is proportional to the number and width of emitted rows, including string payloads. Materialized child buffers can coexist with the growing output.

## Fixture trace

```text
Project p.name                              2 rows
  Filter d.specialty = 'Cardiology'         2 rows
    Join a.doctor_id = d.id                 3 rows
      Join a.patient_id = p.id              3 rows
        Scan appointments AS a              3 rows
        Scan patients AS p                  2 rows
      Scan doctors AS d                     2 rows
```

Appointment IDs 101 and 102 both join to patient 10 and cardiologist 1. Appointment 103 joins to patient 20 and doctor 2, which the filter removes. The trace shows fixture cardinalities for the implemented plan. The CLI prints the result rows. With `--join hash`, it also writes a line of row counts per join to stderr. With `--planner greedy` or `--planner dp`, the physical plan uses hash joins and pushed-down filters, and stderr includes estimated rows and cost. See the [greedy planner walkthrough](greedy-planner.md).

## Command behavior and verification

`cargo run -- demo` loads the fixture under the Cargo package directory, so the CLI can be invoked from another working directory as long as its bundled fixture remains in place. It prints CSV to stdout, escaping field quotes and delimiters. `--help` prints usage. Invalid arguments return status 2. Loading and output errors go to stderr with status 1.

[Execution tests](../tests/execution.rs) verify the demo CLI, fixture result as a multiset, six duplicate-key combinations, empty inputs on both sides, unmatched keys, self-join aliases, filters, and binding errors. [CSV tests](../tests/csv_loading.rs) verify quoted UTF-8, escaped quotes, multiline records, integer boundaries, empty tables, and filename and row information on malformed input.
