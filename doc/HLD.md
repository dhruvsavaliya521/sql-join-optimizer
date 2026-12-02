# High-level design — SQL Join Optimizer and Executor

## What we’re building

A single-process, in-memory query engine in Rust that loads synthetic CSV tables, runs a small subset of SQL, and chooses an order for joining tables. Users will be able to run the same query in written order or use a greedy or dynamic-programming planner. `EXPLAIN ANALYZE` will show the chosen plan, estimated and actual row counts, and execution timings so users can see where the planner saved work or made a poor estimate.

## The problem

A query can have several valid join orders that return the same rows, including duplicates. Those orders can produce very different numbers of intermediate rows. Larger intermediates take more memory to hold and give later operators more rows to process. The engine has to choose an order before it knows the actual sizes of those intermediates.

Consider a query for patients who had appointments with cardiologists. In an illustrative dataset with 100,000 appointments and 1,000 cardiology appointments, joining appointments to patients first produces 100,000 rows before the specialty restriction takes effect. Filtering doctors to cardiologists and joining them to appointments first passes only 1,000 rows to the patient join. Both orders return the same 1,000 patient-name rows, including repeated names from separate appointments.

## How we’re solving it

```mermaid
flowchart LR
    CSV[Typed CSV files] --> Catalog[In-memory catalog]
    Query[SQL query] --> Bind[Parse and bind]
    Catalog --> Bind
    Bind --> Planner[Join planner]
    Catalog --> Planner
    Planner --> Executor[Executor]
    Catalog --> Executor
    Executor --> Results[Query results]
    Planner --> Explain[Plan and estimates]
    Executor --> Analyze[Actual rows and timings]
    Explain --> Analyze
```

| Component | Responsibility |
|---|---|
| Catalog | Load typed tables into memory and provide schemas, row counts, and distinct-value counts. |
| SQL front end | Resolve tables, aliases, and column references and validate types before planning. |
| Planner | Push single-table filters down, estimate intermediate row counts, and score legal join orders by predicted work. |
| Executor | Run scans, filters, joins, and projections. Keep nested loops as the correctness reference and use hash joins for planned execution. |
| Diagnostics | Show the estimated plan with `EXPLAIN` and compare estimates against observed execution with `EXPLAIN ANALYZE`. |

The planner represents table aliases as vertices and join predicates as edges. Each step adds one table that has a join predicate connecting it to the current result. This produces a left-deep plan and avoids Cartesian products. Greedy planning picks the cheapest next legal step. Subset dynamic programming compares alternative paths to each set of joined tables and finds the lowest estimated-cost plan within the supported search space. Estimates use simple table statistics, so skewed data can make the lowest estimated-cost plan slower in practice.

## Scope and delivery

The first version uses CSV inputs, integer join keys, equality filters, and inner equijoins. Optimized planning starts with connected, tree-shaped join graphs. Intermediate results are materialized in memory so their sizes are easy to inspect.

Milestone 1 delivers the typed CSV loader, Rust query objects, and a written-order nested-loop executor. Milestone 2 adds [hash joins and per-join row counts](hash-join.md). Milestone 3 adds [statistics, filter pushdown, and greedy planning](greedy-planner.md). Milestone 4 adds [subset dynamic programming](dp-planner.md). Milestone 5 adds the [SQL interface and execution diagnostics](sql-and-diagnostics.md).

## How we verify the optimizer

- Compare every tested plan against the reference executor as a multiset, including duplicate counts.
- Enumerate legal orders for small queries and check that dynamic programming finds the minimum estimated cost.
- Compare written, greedy, and dynamic-programming orders on uniform and skewed datasets. Measure intermediate rows and planning and execution time separately, and identify the first operator whose estimate diverges from reality.

See the [four-table benchmark](benchmark.md) for results from every legal order, including the skewed case where the optimizer missed the fastest measured order.

The [low-level design index](README.md) covers module internals and data structures.
