# Low-level design

| Area | Source | Design |
|---|---|---|
| Public entry point and result | [lib.rs](../src/lib.rs) | [Execution and CLI](execution.md) |
| Value, schema, table, and catalog | [data.rs](../src/data.rs) | [Data and CSV](data-and-csv.md) |
| CSV parsing, row diagnostics, and loading | [csv.rs](../src/csv.rs) | [Data and CSV](data-and-csv.md) |
| Structured errors | [error.rs](../src/error.rs) | [Data and CSV](data-and-csv.md) and [Query binding](query-binding.md) |
| Query objects and qualified column names | [query.rs](../src/query.rs) | [Query binding](query-binding.md) |
| Name resolution and physical operator tree | [plan.rs](../src/plan.rs) | [Query binding](query-binding.md) |
| Scan, join, filter, and projection | [executor.rs](../src/executor.rs) | [Execution and CLI](execution.md) |
| Fixture, demo command, and CSV result writer | [demo.rs](../src/demo.rs), [main.rs](../src/main.rs) | [Execution and CLI](execution.md) |
| Hash join and per-join statistics | [hash_join.rs](../src/hash_join.rs), [lib.rs](../src/lib.rs) | [Hash join walkthrough](hash-join.md) |
| Statistics and greedy planning | [statistics.rs](../src/statistics.rs), [greedy.rs](../src/greedy.rs) | [Greedy planner walkthrough](greedy-planner.md) |
| Shared cost model and dynamic programming | [cost.rs](../src/cost.rs), [dp.rs](../src/dp.rs) | [DP walkthrough](dp-planner.md) |
| SQL and catalog input | [sql.rs](../src/sql.rs), [catalog_file.rs](../src/catalog_file.rs) | [SQL and diagnostics](sql-and-diagnostics.md) |
| Query preparation and profiling | [diagnostics.rs](../src/diagnostics.rs), [executor.rs](../src/executor.rs) | [SQL and diagnostics](sql-and-diagnostics.md) |
| Four-table experiment | [join_benchmark.rs](../examples/join_benchmark.rs) | [Benchmark results and method](benchmark.md) |

```mermaid
flowchart LR
    Files[CSV files] --> Loader[Typed CSV loader]
    Loader --> Catalog[Catalog]
    Catalog --> Binder[Query binder]
    SQL[SQL file] --> Parse[SQL parser]
    Parse --> Query[Rust query structs]
    Query --> Binder
    Binder --> Plan[Written-order, greedy, or DP physical plan]
    Plan --> Executor[Materializing executor]
    Executor --> Result[QueryResult]
    Result --> CLI[CSV stdout]
    Plan --> Diagnostics[Plan diagnostics]
    Executor --> Diagnostics
```

The library boundary takes an immutable catalog and a query by reference. Binding resolves names and checks types before the executor reads table rows. The executor applies positional operations to owned rows. Both the library and CLI preserve duplicate results, with row order unspecified.
