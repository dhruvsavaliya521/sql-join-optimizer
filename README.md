# SQL Join Optimizer and Executor in Rust

The in-memory executor loads typed CSV tables and runs queries represented as Rust structs. It supports nested-loop and hash joins in written order, equality filters, and projection.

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

## Verify

```sh
cargo fmt --check
cargo test
```

The tests verify the disk-backed fixture and compare both join algorithms across deterministic inputs with duplicates, empty tables, and unmatched keys.

## Design

See the [high-level design](doc/HLD.md) for the project goals and the [hash join walkthrough](doc/hash-join.md) for the build and probe phases. The [low-level design index](doc/README.md) covers the individual modules.
