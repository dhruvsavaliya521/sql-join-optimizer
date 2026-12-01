# SQL Join Optimizer and Executor in Rust

Milestone 1 implements the in-memory reference executor. It loads typed CSV tables and runs a query represented as Rust structs. The executor scans the tables, joins them in written order with nested loops, applies equality filters, and projects the requested columns.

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

Each matching appointment contributes a result row, so Mira appears twice.

## Verify

```sh
cargo fmt --check
cargo test
```

The tests verify the disk-backed fixture, join output multiplicities, empty inputs, unmatched keys, qualified references, and malformed CSV.

## Design

Start with the [low-level design index](doc/README.md). It covers the data model, loader, query binding, execution, errors, fixture, and planned interfaces for hash join, join ordering, SQL, and `EXPLAIN ANALYZE`.
