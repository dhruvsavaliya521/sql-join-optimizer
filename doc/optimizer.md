# Optimizer and diagnostics design for later milestones

The engine supports written-order execution using nested loops or [hash joins](hash-join.md). The following design describes the planned extension points and verification criteria.

The [greedy planner](greedy-planner.md) and [subset DP planner](dp-planner.md) share a cost model and physical executor.

## Milestone 5 · SQL and diagnostics

- Translate the supported SQL subset into validated query structures. Accept projections, aliases, explicit inner equijoins, and conjunctive literal equality filters. Resolve unqualified names only when unambiguous. Reject NULLs, unsupported operators, and disconnected inputs.
- Add a schema declaration and CLI inputs for query file, catalog, and planner. Preserve the disk-backed `demo` command.
- `run` prints the result. `explain` renders estimates and chosen order without executing. `analyze` executes and associates each plan node with actual output rows, elapsed time, and available hash build and probe counts. Measure planning and execution separately, with data loading and rendering outside both timers. Define whether node timing includes child execution.

## Final experiment

Use a four-table query with clinics joined through appointments and a clinic-region filter. Generate seeded uniform and skewed data while keeping doctor counts stable and changing the cardiologists' appointment share. Use the same preloaded data for all plans in a trial. Enumerate all legal left-deep orders and compare their output multisets before timing.

Record separate planning time, median execution time from repeated release runs, and intermediate join rows excluding the final join output. Compare estimates with actual rows in input-to-output order and identify the first divergence. Record seed, generator settings, machine, build command, and repetition count. For the memory experiment, hold the order fixed and compare row-index and cloned-row hash tables using wide text payloads and the same peak-memory measurement method.
