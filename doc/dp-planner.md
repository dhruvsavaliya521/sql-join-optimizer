# Milestone 4 — Dynamic-programming join planning

The DP planner finds the minimum estimated-cost connected left-deep plan under the engine's cost model. A left-deep plan starts with one table and joins one more table at each step. Both optimized planners use the same statistics, push filters to the base inputs, and execute with hash joins.

```sh
cargo run --quiet -- demo --planner dp
```

The CLI writes results as CSV to stdout and prints the join order, plan estimates, and actual hash join counters to stderr. Library callers use `execute_dp(&catalog, &query)`, which returns the `PlanEstimate` and the `ExecutionReport`. The DP planner accepts up to 16 table aliases, including multiple aliases for a single table. It checks the limit before collecting statistics or allocating the subset table.

## Estimating a subset

The estimate for a connected subset is the product of its filtered base row counts divided by the product of its internal edge divisors. An edge divisor is the larger of the two endpoint distinct counts after applying base-table constraints. A fixed key has one distinct value, and an unconstrained key's base distinct count is capped at the filtered base row estimate with a floor of one. A zero-row input produces a zero-row subset estimate.

The implementation multiplies factors in original source order. It divides each source's row factor by its incoming edge divisor if both endpoints are in the subset. Each written join introduced exactly one edge, so this accounts for every internal edge once. The result depends only on the subset of aliases. Greedy and DP both use this estimate, which lets their scores be compared directly.

Extending a prefix adds the new table's scan cost plus the estimated input and output rows of the hash join. For any given subset, all orders have the same estimated output cardinality and the same legal extensions. A cheaper prefix therefore remains at least as cheap under the same next join. This is why DP only needs to keep one winner per subset. The score models work in relative units. Actual runtimes also depend on factors such as key distribution, row width, and allocation.

## Searching the subsets

1. Give each table alias a bit, and initialize one state per singleton with its filtered row estimate and base scan cost.
2. Visit masks in increasing numeric order. Adding a bit always produces a larger mask, so a reachable prefix has its final winning cost before its extensions are considered.
3. For each edge that crosses from the prefix to an unjoined alias, score the extension. Store the new state's row estimate, lowest cost, predecessor mask, and oriented edge. Equal scores keep the first state found in mask and written edge order.
4. Walk backward from the full mask and reverse the recovered edges. Rebind the physical column offsets in that order and execute the resulting plan.

With `n` aliases, the state table uses `O(2^n)` space. Scanning the edges of a tree for each reachable mask takes `O(n × 2^n)` time in the worst case. Estimating a new mask takes `O(n)`, and the resulting row estimate is reused across all candidates for that mask, so search stays within the same bound after gathering statistics.

## What the tests show

- On the appointment demo, greedy and DP both choose `a → d → p` at estimated cost 17.50 and return two `Mira` rows.
- On a four-table chain, greedy picks the cheapest starting pair and finishes at 14.50. DP chooses a different start and finishes at 13.50. These numbers are estimated work scores.
- The integration tests enumerate all permutations of several small join graphs, discard orders that would need a Cartesian product, and score the rest independently. Each legal order returns the same result multiset as DP, and the DP score equals the minimum. Cases include duplicates, an empty input, a singleton, and both sides of the alias limit.
