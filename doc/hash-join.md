# Milestone 2 — Hash join

## What changed

The executor can now run the same written join order with nested loops or a hash join. Nested loops compare every pair of input rows. Hash join indexes one input by its integer key, so each row on the other input can look up its matches directly. Both algorithms implement the same inner equijoin and preserve duplicate matches.

## Build and probe, step by step

1. The binder resolves qualified names to positions in each input, checks that both keys are `Int64`, and puts the selected `JoinAlgorithm` on each bound `Plan::Join`.
2. The executor materializes the logical left and right inputs. The hash join chooses the input with fewer actual rows as its **build side** and uses the other input as its **probe side**. A tie builds on the right.
3. The build phase fills a `HashMap<i64, Vec<usize>>`. Each integer key maps to every row position with that key in the build input. The map holds positions, so building the index does not clone the rows or their text payloads.
4. The probe phase looks up each probe row's key. A missing key emits zero rows. Each stored position for a matching key emits one joined row.
5. Each result is assembled with the logical left cells followed by the logical right cells. This layout keeps the binder's column positions valid when the build side switches. The executor records the join's counters after the join finishes.

## Worked example

Suppose the logical left rows are `(7, A)` and `(7, B)`, and the logical right rows are `(7, X)`, `(7, Y)`, and `(7, Z)`. The left side builds the index `{7: [0, 1]}`. Probing with `X` finds both positions and emits the pairs `(A, X)` and `(B, X)`. Probing with `Y` and `Z` adds four more. That gives two build rows, three probe rows, and six output rows.

## Run and inspect

```sh
cargo run --quiet -- demo --join hash
```

The demo prints `name`, `Mira`, and `Mira` as CSV on stdout. The two diagnostic lines go to stderr.

```text
Hash join 1: build=2 (right), probe=3, output=3
Hash join 2: build=2 (right), probe=3, output=3
```

The first join indexes patients and probes with appointments. The second indexes doctors and probes with the three rows from the first join. Its output counter is three because the specialty filter runs afterward and removes one row. `cargo run --quiet -- demo` runs the nested-loop reference on the same fixture.

Library callers can use `execute_with_algorithm(&catalog, &query, JoinAlgorithm::Hash)`. The returned `ExecutionReport` contains the projected `QueryResult` and one `HashJoinStats` per hash join in execution order. Each record contains the build side, rows indexed, rows probed, and rows emitted before subsequent operators. A query that uses nested loops or has no joins has an empty hash statistics list.

## Cost and verification

For `B` build rows, `P` probe rows, and `K` emitted pairs, ordinary hash-table behavior gives expected work of `O(B + P + K)` before copying result cells. The index uses `O(B)` space. The inputs and output still consume memory together during a join, and duplicate-heavy keys can make `K` large. Changing the join algorithm leaves the written join sequence and filter placement in place.

The [integration tests](../tests/execution.rs) compare both executors as multisets across 64 deterministic, seeded input pairs. The cases include empty inputs, both build sides, ties, negative keys, and repeated keys. A separate case checks all six pairs in a two-by-three match. The CLI fixture test checks both diagnostic lines and the final CSV.
