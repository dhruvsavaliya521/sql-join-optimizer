# Query representation and binding

## Query objects

| Object | Fields and meaning |
|---|---|
| `Source` | `table` is the catalog lookup name. `alias` qualifies this occurrence in the query. |
| `ColumnRef` | `alias` and `name` together identify a column. For example, `a.id` and `p.id` are separate identities. |
| `Join` | Introduces a new `source` and compares the `left` and `right` column references for integer equality. |
| `Filter` | Compares a named column to a typed `literal` for equality. |
| `Query` | One `from` source, a written-order `joins` list, conjunctive `filters`, and a nonempty ordered `projection`. |

Queries can contain zero joins or zero filters. They can project a column more than once, and output columns can share a display name. Qualified names are mandatory in the Rust query representation. The [SQL parser](sql-and-diagnostics.md) resolves unqualified names before handing the query to the binder.

## Positional binding

The binder assigns each query alias a source index in written order. A `BoundColumn` pairs that index with a zero-based column position in the source schema. Those positions stay valid while the planner considers different join orders.

1. Register the `FROM` alias and resolve its catalog table.
2. For each join, register the new source and resolve both key references. Both must be `Int64`, and exactly one must refer to the new source. Store the pair as a graph edge.
3. Resolve filters and projections after binding all sources. Group each filter under its source for pushdown, and retain its original order for the reference plan.
4. After a join order is selected, construct the physical plan and calculate source offsets in that order. Convert each local column position into the position expected by the join, filter, or projection.

A join can use either spelling of the equality predicate. A source must have a distinct nonempty alias. Forward references and references to unknown columns yield `UnknownColumn`. An existing alias yields `DuplicateAlias`. A predicate between two old columns or two new columns yields `InvalidJoin`. A declared type incompatible with the predicate yields `TypeMismatch`. Empty projections yield `EmptyProjection`. The library returns the first binding error it encounters, including for empty tables.

## Physical objects

| `Plan` variant | Fields |
|---|---|
| `Scan` | Borrowed `Table` and its query alias. |
| `Join` | Left and right child plans, a zero-based key position in each child, and the selected `JoinAlgorithm`. |
| `Filter` | Child plan and a vector of child positions paired with borrowed literal values. |
| `Project` | Child plan and ordered positions in its output. |

The plan borrows the catalog's tables and the query's literals for one execution. The binder's name map is temporary. Every operator position is valid because the binder uses schema widths, scans preserve schema order, and joins append right cells after left cells.
