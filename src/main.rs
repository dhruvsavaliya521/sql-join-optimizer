use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use sql_join_optimizer::{
    BuildSide, GreedyPlan, JoinAlgorithm, QueryResult, data::Value, demo, execute_greedy,
};

const USAGE: &str = "Usage: sql-join-optimizer demo [--join nested-loop|hash | --planner greedy]";

enum DemoMode {
    Written(JoinAlgorithm),
    Greedy,
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mode = match args.as_slice() {
        [command] if command == "demo" => DemoMode::Written(JoinAlgorithm::NestedLoop),
        [command, flag, planner]
            if command == "demo" && flag == "--planner" && planner == "greedy" =>
        {
            DemoMode::Greedy
        }
        [command, flag, algorithm] if command == "demo" && flag == "--join" => {
            match algorithm.to_str() {
                Some("nested-loop") => DemoMode::Written(JoinAlgorithm::NestedLoop),
                Some("hash") => DemoMode::Written(JoinAlgorithm::Hash),
                _ => return usage_error(),
            }
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => return usage_error(),
    };

    match run_demo(mode) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn usage_error() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn run_demo(mode: DemoMode) -> Result<(), Box<dyn std::error::Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo");
    let mut diagnostics = io::stderr().lock();
    let report = match mode {
        DemoMode::Written(algorithm) => demo::run_with_algorithm(&directory, algorithm)?,
        DemoMode::Greedy => {
            let catalog = demo::load_catalog(&directory)?;
            let (plan, report) = execute_greedy(&catalog, &demo::query())?;
            write_estimates(&mut diagnostics, &plan)?;
            report
        }
    };
    write_result(io::stdout().lock(), &report.result)?;
    for (index, stats) in report.hash_joins.iter().enumerate() {
        let side = match stats.build_side {
            BuildSide::Left => "left",
            BuildSide::Right => "right",
        };
        writeln!(
            diagnostics,
            "Hash join {}: build={} ({}), probe={}, output={}",
            index + 1,
            stats.build_rows,
            side,
            stats.probe_rows,
            stats.output_rows
        )?;
    }
    Ok(())
}

fn write_estimates(mut output: impl Write, plan: &GreedyPlan) -> io::Result<()> {
    let order = plan
        .scans
        .iter()
        .map(|scan| scan.alias.as_str())
        .collect::<Vec<_>>();
    writeln!(output, "Greedy join order: {}", order.join(" -> "))?;
    for scan in &plan.scans {
        writeln!(
            output,
            "Scan {}: input={}, estimated output={:.2}, cost={:.2}",
            scan.alias, scan.input_rows, scan.estimated_rows, scan.cost
        )?;
    }
    for join in &plan.joins {
        writeln!(
            output,
            "Join {}: estimated output={:.2}, cumulative cost={:.2}",
            join.added_alias, join.estimated_rows, join.cost
        )?;
    }
    writeln!(output, "Total estimated cost: {:.2}", plan.cost)
}

fn write_result(mut output: impl Write, result: &QueryResult) -> io::Result<()> {
    write_record(&mut output, &result.columns)?;
    for row in &result.rows {
        let fields = row.iter().map(|value| match value {
            Value::Int64(number) => std::borrow::Cow::Owned(number.to_string()),
            Value::Text(text) => std::borrow::Cow::Borrowed(text.as_str()),
        });
        write_record(&mut output, fields)?;
    }
    output.flush()
}

fn write_record(
    mut output: impl Write,
    fields: impl IntoIterator<Item = impl AsRef<str>>,
) -> io::Result<()> {
    for (index, field) in fields.into_iter().enumerate() {
        if index != 0 {
            output.write_all(b",")?;
        }
        let field = field.as_ref();
        if field.contains([',', '"', '\r', '\n']) {
            write!(output, "\"{}\"", field.replace('"', "\"\""))?;
        } else {
            output.write_all(field.as_bytes())?;
        }
    }
    output.write_all(b"\n")
}
