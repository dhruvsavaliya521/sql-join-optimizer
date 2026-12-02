# Milestone 3 — Greedy join planning

## What changes when you select the planner

`execute_greedy(&catalog, &query)` returns a `GreedyPlan` with estimates and an `ExecutionReport` with the query result and actual hash join counts. It chooses a join order, pushes each literal filter down to its source, and runs the plan with hash joins. The written-order entry points are available as a reference.

```sh
cargo run --quiet -- demo --planner greedy
```

The demo writes the chosen alias order, estimated scan and join output rows, cumulative costs, and actual hash join counts to stderr. It writes the result as CSV to stdout.

## How it works

1. **Bind the query.** Each alias gets a source index in written order, and each qualified column resolves to its source and local column position. Each new alias must have one integer equijoin to a previous alias. This structure forms a connected tree. A join with both keys on the same side of that boundary is rejected, and a forward or unknown column reference is reported during binding.
2. **Collect statistics.** For each source, count rows and distinct values in the columns referenced by joins and filters. The counts come from the unfiltered input. The planner calculates these statistics on demand from the loaded tables.
3. **Estimate filtered scans.** Divide the base row count by the column's distinct-value count for each equality predicate on a different column. Repeated identical predicates contribute once. Contradictory equalities on the same column imply an empty scan. Different columns are treated as independent. Empty input stays empty.
4. **Choose a starting pair.** Score each graph edge as a possible first join. Both input orientations have the same theoretical cost, so evaluate the orientation that starts with the earlier written alias. Break equal scores by the written source indices of the pair.
5. **Extend the plan.** Consider each edge that connects the current result to an unjoined alias. Add the alias with the lowest cumulative score, breaking ties by written source order. Repeat until all aliases are included. For a single table, the plan is just the filtered scan and projection.
6. **Build and run the physical plan.** Place local filters directly above their scans. Recalculate physical column offsets for the chosen order so join predicates and the final projection refer to the correct columns. The hash join selects its build side from actual input sizes.

## Estimates and work scores

| Item | Rule |
|---|---|
| Scan cost | Count every input row once, including rows removed by an early filter. |
| Effective distinct count | A key fixed by an equality predicate has one distinct value when the input estimate is positive. Otherwise cap its base distinct count by the filtered base rows, with a minimum of one for a positive input. |
| Join output | Multiply the filtered base row counts for the resulting subset and divide by the larger effective distinct count on each internal edge. A zero-row input gives zero. |
| Join cost | Add both child costs and the estimated build, probe, and emitted row counts. Projecting columns has no separate score in this model. |

The planner carries fractional estimates and scores through its calculations. The CLI displays two decimal places. Scores measure relative work, and the model assumes roughly uniform key frequencies and overlapping value domains. Each subset uses the same cardinality estimate regardless of which join order produced it. [Dynamic programming](dp-planner.md) uses the same rule.

Greedy search examines at most a quadratic number of extensions in the number of sources. Computing each candidate's row estimate in canonical source order adds a linear pass. Choosing the cheapest next step can miss a cheaper complete order.

## Worked demo

The fixture starts in written order as appointments (`a`), patients (`p`), and doctors (`d`). The local specialty filter estimates one doctor from two rows and two distinct specialties.

| First join candidate | Estimated output rows | Estimated cost |
|---|---:|---:|
| Appointments → patients | 3.00 | 13.00 |
| Appointments → filtered doctors | 1.50 | 10.50 |

Greedy starts with appointments and doctors, then adds patients for a cumulative estimated cost of 17.50. The first join actually emits two rows because two of the three appointments share the cardiologist's key. The written-order hash join emits three rows at its first join. Both return the same two projected rows.

The [integration tests](../tests/execution.rs) check the chosen order, filter pushdown, estimates and counters, equivalent result multisets, reordering across the original `FROM` alias, stable ties, and empty inputs.
