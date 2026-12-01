# Optimizer and diagnostics design for later milestones

Milestone 1 supplies the written-order nested-loop reference. The following design describes the planned extension points and verification criteria.

## Milestone 2 · Hash join

- Bind both key positions against their physical child schemas. Keep logical joined row order as left cells followed by right cells regardless of which child builds the hash index.
- Use `HashMap<i64, Vec<usize>>` to map each build key to every matching position in the materialized build input. Probe by key, then emit one row per build position. Expected work is `O(B + P + K)` for build rows, probe rows, and emitted pairs, before accounting for row copying.
- Use estimated build footprint when available to choose the build side. Record build, probe, and output counts. Compare output against nested-loop multisets on seeded small inputs, including both build orientations, empty inputs, and repeated keys.

## Milestones 3 and 4 · Statistics, greedy search, and subset DP

| Responsibility | Proposed contract |
|---|---|
| Base statistics and filters | Collect row counts and distinct counts for relevant columns. Push a filter to the alias it references. Estimate equality as `rows / distinct`, short-circuit empty inputs, and define rounding and filtered distinct-count rules before comparing plans. |
| Join graph | Use one vertex per alias, even when aliases use the same catalog table, with one typed equijoin predicate per edge. Validate the initial optimized scope as a connected tree and reject unsupported shapes. |
| Join estimates | Start from `left_rows × right_rows / max(left_distinct, right_distinct)`. Use a canonical calculation for each connected subset so its row estimate is stable across orders. Handle empties directly. |
| Work score | Accumulate child costs plus estimated build, probe, and output rows for each join. Track scores as units of estimated work. |
| Written order | Apply the declared sequence through the same physical operators and costing rules for comparison. |
| Greedy order | Fix a stable source ordering for ties. Choose the cheapest legal starting pair, then the cheapest legal extension until all aliases are present. |
| Dynamic programming | Store the cheapest predecessor for each reachable bitmask. Initialize singletons, extend connected subsets by one adjacent vertex, and reconstruct the winning left-deep sequence from the full mask. |

The DP search has up to `O(2^n)` states and `O(n × 2^n)` candidate extensions before costing overhead. Enforce a documented table limit before allocating the table. One winner per subset relies on subset-invariant cardinality and a single physical hash-join strategy without required sort properties. Independently enumerate legal orders on small fixtures to verify the minimum cost, and compare the plan results as multisets.

## Milestone 5 · SQL and diagnostics

- Translate the supported SQL subset into validated query structures. Accept projections, aliases, explicit inner equijoins, and conjunctive literal equality filters. Resolve unqualified names only when unambiguous. Reject NULLs, unsupported operators, and disconnected inputs.
- Add a schema declaration and CLI inputs for query file, catalog, and planner. Preserve the disk-backed `demo` command.
- `run` prints the result. `explain` renders estimates and chosen order without executing. `analyze` executes and associates each plan node with actual output rows, elapsed time, and available hash build and probe counts. Measure planning and execution separately, with data loading and rendering outside both timers. Define whether node timing includes child execution.

## Final experiment

Use a four-table query with clinics joined through appointments and a clinic-region filter. Generate seeded uniform and skewed data while keeping doctor counts stable and changing the cardiologists' appointment share. Use the same preloaded data for all plans in a trial. Enumerate all legal left-deep orders and compare their output multisets before timing.

Record separate planning time, median execution time from repeated release runs, and intermediate join rows excluding the final join output. Compare estimates with actual rows in input-to-output order and identify the first divergence. Record seed, generator settings, machine, build command, and repetition count. For the memory experiment, hold the order fixed and compare row-index and cloned-row hash tables using wide text payloads and the same peak-memory measurement method.
