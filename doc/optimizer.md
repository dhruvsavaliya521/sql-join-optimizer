# Optimizer and diagnostics design for later milestones

The engine supports written-order execution using nested loops or [hash joins](hash-join.md). The following design describes the planned extension points and verification criteria.

The [greedy planner](greedy-planner.md) and [subset DP planner](dp-planner.md) share a cost model and physical executor.

The [SQL interface](sql-and-diagnostics.md) supports `run`, `explain`, and `analyze`, with reproducible uniform and skewed three-table data.

## Final experiment

Use a four-table query with clinics joined through appointments and a clinic-region filter. Generate seeded uniform and skewed data while keeping doctor counts stable and changing the cardiologists' appointment share. Use the same preloaded data for all plans in a trial. Enumerate all legal left-deep orders and compare their output multisets before timing.

Record separate planning time, median execution time from repeated release runs, and intermediate join rows excluding the final join output. Compare estimates with actual rows in input-to-output order and identify the first divergence. Record seed, generator settings, machine, build command, and repetition count. For the memory experiment, hold the order fixed and compare row-index and cloned-row hash tables using wide text payloads and the same peak-memory measurement method.
