# Optimizer, diagnostics, and benchmark

The engine supports written-order execution using nested loops or [hash joins](hash-join.md).

The [greedy planner](greedy-planner.md) and [subset DP planner](dp-planner.md) share a cost model and physical executor.

The [SQL interface](sql-and-diagnostics.md) supports `run`, `explain`, and `analyze`, with reproducible uniform and skewed three-table data.

## Final experiment

The [four-table benchmark](benchmark.md) compares all legal left-deep orders with written, greedy, and DP planning. It documents the data generator, result checks, median planning and execution times, intermediate row counts, and peak resident memory.
