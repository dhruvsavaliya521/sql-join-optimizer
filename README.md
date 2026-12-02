# SQL Join Optimizer and Executor in Rust

The in-memory executor loads typed CSV tables and runs queries from SQL files or Rust structs. It supports nested-loop and hash joins in written order and cost-based greedy and dynamic-programming ordering with filter pushdown.

## Run the demo

From the project directory, with stable Rust 1.88 or newer:

```sh
cargo run -- demo
```

The CLI reads the three files in [fixtures/demo](fixtures/demo) and prints:

```csv
name
Mira
Mira
```

Each matching appointment contributes a result row, so Mira appears twice. To run the same query with hash join and see build, probe, and output row counts on stderr, run `cargo run -- demo --join hash`.

Run either cost-based planner on the same fixture to see the chosen order, estimates, and actual hash join counters.

```sh
cargo run -- demo --planner greedy
cargo run -- demo --planner dp
```

To see the chosen plan alongside actual row counts and timings:

```sh
cargo run --quiet -- analyze --query fixtures/demo/query.sql --catalog fixtures/demo/catalog.tsv
```

See the [SQL and diagnostics walkthrough](doc/sql-and-diagnostics.md) for the catalog format, CLI modes, and reproducible uniform and skewed data.

## Four-table benchmark

The final benchmark checks all 12 legal join orders against written order, greedy, and DP on uniform and skewed data. On uniform data, DP reduced intermediate join rows from 101,000 to 1,059. On skewed data, DP kept the same order and produced 41,987 intermediate rows. The fastest measured order joined clinics first and produced 6,987. See the [benchmark report](doc/benchmark.md) for reproduction commands, all measured plans, and the estimate error behind the skewed result.

## Verify

```sh
cargo fmt --check
cargo test
```

The tests verify the disk-backed fixture and compare both join algorithms across deterministic inputs with duplicates, empty tables, and unmatched keys.

## Design

See the [high-level design](doc/HLD.md) for the project goals and the [hash join walkthrough](doc/hash-join.md) for the build and probe phases. The [greedy planner walkthrough](doc/greedy-planner.md) explains filter pushdown and the cost model. The [DP walkthrough](doc/dp-planner.md) explains how subset search finds the cheapest estimated order. The [low-level design index](doc/README.md) covers the individual modules.
