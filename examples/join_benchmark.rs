//! Release-mode comparison of every legal order for the four-table fixture.

use std::{
    collections::HashMap,
    env, fs, io,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use sql_join_optimizer::{
    QueryResult,
    catalog_file::load_catalog,
    data::{Catalog, Value},
    diagnostics::{self, Planner, PreparedQuery},
    query::Query,
    sql,
};

const QUERY: &str = include_str!("../fixtures/benchmark/query.sql");
const HEADER: &str = "case\torder\tcost\tplan_ms\texec_ms\tintermediate_rows\toutput_rows\tpeak_rss_kib\tjoin_rows_estimated/actual\tfirst_difference";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let usage = "usage: join_benchmark CATALOG [REPETITIONS]";
    let [path, flags @ ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let path = Path::new(path);
    match flags {
        [] => compare(path, 7),
        [repetitions] => compare(path, trial_count(repetitions.to_str().ok_or(usage)?)?),
        [repetitions, case] => {
            let repetitions = trial_count(repetitions.to_str().ok_or(usage)?)?;
            measure(path, repetitions, case.to_str().ok_or(usage)?)
        }
        _ => Err(usage.into()),
    }
}

fn trial_count(raw: &str) -> Result<usize> {
    let value: usize = raw.parse()?;
    if value == 0 {
        return Err("repetition count must be positive".into());
    }
    Ok(value)
}

fn compare(path: &Path, repetitions: usize) -> Result<()> {
    let catalog = load_catalog(path)?;
    let query = sql::parse(&catalog, QUERY)?.query;
    let mut orders = Vec::new();
    enumerate(&query, &mut Vec::new(), &mut orders);
    assert_eq!(orders.len(), 12, "expected a four-table star join");
    let cases: Vec<_> = ["written", "greedy", "dp"]
        .into_iter()
        .map(str::to_owned)
        .chain(
            orders
                .into_iter()
                .map(|aliases| format!("order={}", aliases.join(","))),
        )
        .collect();

    let reference = diagnostics::prepare(&catalog, &query, Planner::Written)?.run();
    let reference = multiset(reference);
    for case in &cases {
        let actual = multiset(prepare(&catalog, &query, case)?.run());
        if actual != reference {
            return Err(format!("result mismatch for {case}").into());
        }
    }
    eprintln!("Verified identical result multisets for 12 legal orders and 3 planners.");
    drop(reference);
    drop(catalog);

    // A fresh process isolates the lifetime RSS high-water mark for each case.
    let executable = env::current_exe()?;
    println!("{HEADER}");
    for case in cases {
        let output = Command::new(&executable)
            .arg(path)
            .arg(repetitions.to_string())
            .arg(&case)
            .output()?;
        if !output.status.success() {
            return Err(format!("{case}: {}", String::from_utf8_lossy(&output.stderr)).into());
        }
        print!("{}", String::from_utf8(output.stdout)?);
    }
    Ok(())
}

fn measure(path: &Path, repetitions: usize, case: &str) -> Result<()> {
    let catalog = load_catalog(path)?;
    let query = sql::parse(&catalog, QUERY)?.query;
    let warm = prepare(&catalog, &query, case)?;
    drop(warm.run());
    drop(warm);

    let mut planning = Vec::with_capacity(repetitions);
    let mut execution = Vec::with_capacity(repetitions);
    for _ in 0..repetitions {
        let plan = prepare(&catalog, &query, case)?;
        planning.push(plan.planning_time);
        let started = Instant::now();
        let result = std::hint::black_box(plan.run());
        execution.push(started.elapsed());
        drop(result);
    }
    // Capture the peak before profiling or printing.
    let peak = peak_rss_kib()?;
    let plan = prepare(&catalog, &query, case)?;
    let analysis = plan.analyze();
    let joins: Vec<_> = plan
        .operators
        .iter()
        .zip(&analysis.operators)
        .filter(|(_, actual)| actual.hash_join.is_some())
        .collect();
    let intermediate: usize = joins
        .iter()
        .take(joins.len().saturating_sub(1))
        .map(|(_, actual)| actual.rows)
        .sum();
    let counts = joins
        .iter()
        .map(|(estimate, actual)| format!("{:.3}/{}", estimate.rows, actual.rows))
        .collect::<Vec<_>>()
        .join(",");
    let first_difference = plan
        .operators
        .iter()
        .zip(&analysis.operators)
        .find(|(estimate, actual)| (estimate.rows - actual.rows as f64).abs() > 0.000_001)
        .map_or_else(
            || "none".into(),
            |(estimate, actual)| {
                format!("{} ({:.3}/{})", estimate.name, estimate.rows, actual.rows)
            },
        );
    let order = plan
        .estimates
        .scans
        .iter()
        .map(|scan| scan.alias.as_str())
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "{case}\t{order}\t{:.3}\t{:.3}\t{:.3}\t{intermediate}\t{}\t{peak}\t{counts}\t{first_difference}",
        plan.estimates.cost,
        median_ms(&mut planning),
        median_ms(&mut execution),
        analysis.result.rows.len(),
    );
    Ok(())
}

fn peak_rss_kib() -> io::Result<u64> {
    // Linux reports the process-wide resident high-water mark in KiB.
    fs::read_to_string("/proc/self/status")?
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::Error::other("Linux process peak RSS (VmHWM) unavailable"))
}

fn median_ms(samples: &mut [Duration]) -> f64 {
    samples.sort_unstable();
    let high = samples.len() / 2;
    let low = (samples.len() - 1) / 2;
    500.0 * (samples[low].as_secs_f64() + samples[high].as_secs_f64())
}

fn prepare<'a>(catalog: &'a Catalog, query: &'a Query, case: &str) -> Result<PreparedQuery<'a>> {
    let planner = match case {
        "written" => Planner::Written,
        "greedy" => Planner::Greedy,
        "dp" => Planner::Dp,
        _ => {
            let aliases: Vec<_> = case
                .strip_prefix("order=")
                .ok_or("unknown benchmark case")?
                .split(',')
                .collect();
            return Ok(diagnostics::prepare_in_order(catalog, query, &aliases)?);
        }
    };
    Ok(diagnostics::prepare(catalog, query, planner)?)
}

fn enumerate<'a>(query: &'a Query, prefix: &mut Vec<&'a str>, orders: &mut Vec<Vec<&'a str>>) {
    if prefix.len() == 1 + query.joins.len() {
        orders.push(prefix.clone());
        return;
    }
    let sources = std::iter::once(query.from.alias.as_str())
        .chain(query.joins.iter().map(|join| join.source.alias.as_str()));
    for alias in sources {
        if prefix.contains(&alias) {
            continue;
        }
        let connected = query.joins.iter().any(|join| {
            (join.left.alias == alias && prefix.contains(&join.right.alias.as_str()))
                || (join.right.alias == alias && prefix.contains(&join.left.alias.as_str()))
        });
        if prefix.is_empty() || connected {
            prefix.push(alias);
            enumerate(query, prefix, orders);
            prefix.pop();
        }
    }
}

fn multiset(result: QueryResult) -> (Vec<String>, HashMap<Vec<Value>, usize>) {
    let mut counts = HashMap::new();
    for row in result.rows {
        *counts.entry(row).or_insert(0) += 1;
    }
    (result.columns, counts)
}
