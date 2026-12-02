# Four-table join benchmark

The query returns patient names for appointments with cardiologists in clinics in the North region. It joins appointments (`a`) to patients (`p`), doctors (`d`), and clinics (`c`). All 12 legal orders produced the same result multiset on each dataset. The uniform dataset returned 59 rows and the skewed dataset returned 1,987, including repeated patient names.

## Reproduce

```sh
python3 scripts/generate_doctor_data.py target/four-table-data --seed 42 --clinics
cargo build --locked --release --example join_benchmark
for distribution in uniform skewed; do
  target/release/examples/join_benchmark "target/four-table-data/$distribution/catalog.tsv" 9
done
```

Use a new data directory when rerunning the generator. The benchmark example uses the [four-table SQL query](../fixtures/benchmark/query.sql). Run it separately with the CLI to inspect individual operators.

```sh
cargo run --release --locked -- analyze --query fixtures/benchmark/query.sql --catalog target/four-table-data/skewed/catalog.tsv --planner dp
```

## Data and method

- Each dataset has 100,000 appointments, 20,000 patients, 1,000 doctors across 100 specialties, and 200 clinics across 20 regions. Ten doctors are cardiologists and ten clinics are in North. Each clinic gets 500 appointments. The ten cardiologists receive 1,000 appointments in the uniform dataset and 40,000 in the skewed dataset.
- The generator uses Python's `Random` with seed 42 for doctor shuffling and patient assignments, and seed 43 for clinic shuffling. The clinic and patient assignments are the same across the two datasets.
- The benchmark checks result multisets before timing. Once a case's worker loads its catalog, it warms up once, then replans and executes nine times against the same in-memory data. The medians exclude file loading, SQL parsing, and rendering. Execution timings use the normal executor. A separate profiled run gathers actual row counts.
- Intermediate rows sum the first two join outputs. The final join and projection are excluded. Linux peak RSS is the process high-water mark (`VmHWM`) for each case in a fresh worker. It includes base data, planning, and execution through the end of the timed trials.
- Recorded on Linux 6.18.64 x86-64 with an AMD EPYC 9V74, three visible logical CPUs and a two-CPU quota, Rust 1.100.1, and Python 3.12.14. Cases ran sequentially. Small timing differences between runs of the same order are expected.

## What the measurements show

| Data | Case | Join order | Median execution | Intermediate rows |
|---|---|---|---:|---:|
| Uniform | Written | a → p → d → c | 36.548 ms | 101,000 |
| Uniform | Greedy | a → d → c → p | 10.418 ms | 1,059 |
| Uniform | DP | a → d → c → p | 9.935 ms | 1,059 |
| Uniform | Fastest explicit order | a → d → c → p | 9.737 ms | 1,059 |
| Skewed | Written | a → p → d → c | 44.300 ms | 140,000 |
| Skewed | Greedy | a → d → c → p | 18.323 ms | 41,987 |
| Skewed | DP | a → d → c → p | 18.492 ms | 41,987 |
| Skewed | Fastest explicit order | c → a → d → p | 10.584 ms | 6,987 |

The join graph is a star centered on appointments. A legal order starts either at appointments or at one of the three leaves followed by appointments. With appointments first there are six orders of the remaining sources. Starting from a leaf gives three choices of leaf with two orders for the remaining sources. All 12 were executed.

Greedy and DP picked the same order on both datasets. The model expects 1,000 rows after joining filtered doctors and 5,000 after joining filtered clinics. With uniform data, the doctor join produces exactly 1,000 rows. The first estimate that differs is the next join, which predicts 50 rows and emits 59.

With skewed data, the doctor filter still estimates the correct 10 rows. The first error is the doctor join, which estimates 1,000 rows and emits 40,000. Both datasets have the same distinct key counts, so the model misses the concentration of appointments on cardiologists. Starting with clinics reduced the first join output from 40,000 to 5,000 and the total intermediate rows from 41,987 to 6,987. The best clinic-first trial also used less peak RSS than DP. The winning measured order costs 251,370 estimated work units, compared with DP's 243,370.

## All measured cases

Planning and execution times are medians in milliseconds. Peak RSS is in KiB. Join row counts are shown as estimate/actual in execution order. Estimated costs are relative work units.

### Uniform

| Case | Order | Cost | Plan ms | Exec ms | Intermediate rows | Peak RSS | Join rows |
|---|---|---:|---:|---:|---:|---:|---|
| written | a → p → d → c | 443,270 | 10.630 | 36.548 | 101,000 | 56,868 | 100,000/100,000, 1,000/1,000, 50/59 |
| greedy | a → d → c → p | 243,370 | 11.031 | 10.418 | 1,059 | 31,688 | 1,000/1,000, 50/59, 50/59 |
| dp | a → d → c → p | 243,370 | 10.909 | 9.935 | 1,059 | 31,708 | 1,000/1,000, 50/59, 50/59 |
| Explicit | a → p → d → c | 443,270 | 10.775 | 38.181 | 101,000 | 56,872 | 100,000/100,000, 1,000/1,000, 50/59 |
| Explicit | a → p → c → d | 451,270 | 10.141 | 36.149 | 105,000 | 56,884 | 100,000/100,000, 5,000/5,000, 50/59 |
| Explicit | a → d → p → c | 245,270 | 11.475 | 10.616 | 2,000 | 31,696 | 1,000/1,000, 1,000/1,000, 50/59 |
| Explicit | a → d → c → p | 243,370 | 10.874 | 9.737 | 1,059 | 31,652 | 1,000/1,000, 50/59, 50/59 |
| Explicit | a → c → p → d | 261,270 | 11.415 | 12.160 | 10,000 | 32,496 | 5,000/5,000, 5,000/5,000, 50/59 |
| Explicit | a → c → d → p | 251,370 | 10.501 | 10.019 | 5,059 | 32,488 | 5,000/5,000, 50/59, 50/59 |
| Explicit | p → a → d → c | 443,270 | 10.769 | 41.364 | 101,000 | 56,864 | 100,000/100,000, 1,000/1,000, 50/59 |
| Explicit | p → a → c → d | 451,270 | 10.734 | 42.508 | 105,000 | 56,784 | 100,000/100,000, 5,000/5,000, 50/59 |
| Explicit | d → a → p → c | 245,270 | 11.159 | 10.688 | 2,000 | 31,664 | 1,000/1,000, 1,000/1,000, 50/59 |
| Explicit | d → a → c → p | 243,370 | 10.930 | 9.961 | 1,059 | 31,696 | 1,000/1,000, 50/59, 50/59 |
| Explicit | c → a → p → d | 261,270 | 10.815 | 11.979 | 10,000 | 32,528 | 5,000/5,000, 5,000/5,000, 50/59 |
| Explicit | c → a → d → p | 251,370 | 10.987 | 10.433 | 5,059 | 32,540 | 5,000/5,000, 50/59, 50/59 |

### Skewed

| Case | Order | Cost | Plan ms | Exec ms | Intermediate rows | Peak RSS | Join rows |
|---|---|---:|---:|---:|---:|---:|---|
| written | a → p → d → c | 443,270 | 10.485 | 44.300 | 140,000 | 56,852 | 100,000/100,000, 1,000/40,000, 50/1,987 |
| greedy | a → d → c → p | 243,370 | 10.940 | 18.323 | 41,987 | 39,896 | 1,000/40,000, 50/1,987, 50/1,987 |
| dp | a → d → c → p | 243,370 | 11.143 | 18.492 | 41,987 | 39,884 | 1,000/40,000, 50/1,987, 50/1,987 |
| Explicit | a → p → d → c | 443,270 | 10.666 | 43.183 | 140,000 | 56,860 | 100,000/100,000, 1,000/40,000, 50/1,987 |
| Explicit | a → p → c → d | 451,270 | 10.799 | 40.860 | 105,000 | 56,892 | 100,000/100,000, 5,000/5,000, 50/1,987 |
| Explicit | a → d → p → c | 245,270 | 10.683 | 28.379 | 80,000 | 42,344 | 1,000/40,000, 1,000/40,000, 50/1,987 |
| Explicit | a → d → c → p | 243,370 | 10.734 | 19.727 | 41,987 | 39,856 | 1,000/40,000, 50/1,987, 50/1,987 |
| Explicit | a → c → p → d | 261,270 | 10.273 | 11.820 | 10,000 | 32,540 | 5,000/5,000, 5,000/5,000, 50/1,987 |
| Explicit | a → c → d → p | 251,370 | 11.488 | 11.632 | 6,987 | 32,484 | 5,000/5,000, 50/1,987, 50/1,987 |
| Explicit | p → a → d → c | 443,270 | 10.745 | 47.304 | 140,000 | 56,860 | 100,000/100,000, 1,000/40,000, 50/1,987 |
| Explicit | p → a → c → d | 451,270 | 10.812 | 40.093 | 105,000 | 56,884 | 100,000/100,000, 5,000/5,000, 50/1,987 |
| Explicit | d → a → p → c | 245,270 | 11.191 | 32.034 | 80,000 | 42,436 | 1,000/40,000, 1,000/40,000, 50/1,987 |
| Explicit | d → a → c → p | 243,370 | 10.304 | 17.750 | 41,987 | 39,868 | 1,000/40,000, 50/1,987, 50/1,987 |
| Explicit | c → a → p → d | 261,270 | 11.069 | 12.267 | 10,000 | 32,544 | 5,000/5,000, 5,000/5,000, 50/1,987 |
| Explicit | c → a → d → p | 251,370 | 10.424 | 10.584 | 6,987 | 32,508 | 5,000/5,000, 50/1,987, 50/1,987 |
