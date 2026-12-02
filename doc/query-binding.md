# Query representation and binding

## Query objects

| Object | Fields and meaning |
|---|---|
| `Source` | `table` is the catalog lookup name. `alias` qualifies this occurrence in the query. |
| `ColumnRef` | `alias` and `name` together identify a column. For example, `a.id` and `p.id` are separate identities. |
| `Join` | Introduces a new `source` and compares the `left` and `right` column references for integer equality. |
| `Filter` | Compares a named column to a typed `literal` for equality. |
| `Query` | One `from` source, a written-order `joins` list, conjunctive `filters`, and a nonempty ordered `projection`. |

Queries can contain zero joins or zero filters. They can project a column more than once, and output columns can share a display name. Qualified names are mandatory in the Rust query representation.

## Positional binding

`plan::bind` builds a left-deep tree. Each step records the new table's columns in a `Binding` map from `ColumnRef` to its absolute output position and declared type.

1. Register the `FROM` alias and add its table's columns starting at offset zero.
2. For each join, snapshot the current output width as the new table's offset. Register the new source, then resolve its two predicate operands. Both must have type `Int64`, and exactly one must refer to the new table. The binder puts the key positions in physical left and right order, subtracting the offset from the right position to make it local to that scan.
3. Resolve the filters against the full joined schema and check their types against the supplied literals.
4. Resolve projection references to the positions required by the caller.

A join can use either spelling of the equality predicate. A source must have a distinct nonempty alias. Forward references and references to unknown columns yield `UnknownColumn`. An existing alias yields `DuplicateAlias`. A predicate between two old columns or two new columns yields `InvalidJoin`. A declared type incompatible with the predicate yields `TypeMismatch`. Empty projections yield `EmptyProjection`. The library returns the first binding error it encounters, including for empty tables.

## Physical objects

| `Plan` variant | Fields |
|---|---|
| `Scan` | Borrowed `Table`. |
| `Join` | Left and right child plans, a zero-based key position in each child, and the selected `JoinAlgorithm`. |
| `Filter` | Child plan and a vector of child positions paired with borrowed literal values. |
| `Project` | Child plan and ordered positions in its output. |

The plan borrows the catalog's tables and the query's literals for one execution. The binder's name map is temporary. Every operator position is valid because the binder uses schema widths, scans preserve schema order, and joins append right cells after left cells.
