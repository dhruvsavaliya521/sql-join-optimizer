use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use sql_join_optimizer::{
    BuildSide, JoinAlgorithm, PlanEstimate, QueryResult,
    catalog_file::load_catalog,
    data::Value,
    demo,
    diagnostics::{self, Analysis, Planner, PreparedQuery},
    execute_dp, execute_greedy,
    sql::{self, StatementMode},
};

const USAGE: &str = "Usage:\n  sql-join-optimizer demo [--join nested-loop|hash | --planner greedy|dp]\n  sql-join-optimizer run|explain|analyze --query FILE --catalog FILE [--planner written|greedy|dp]";

enum DemoMode {
    Written(JoinAlgorithm),
    Greedy,
    Dp,
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [command, flags @ ..] = args.as_slice()
        && let Some(mode) = match command.to_str() {
            Some("run") => Some(StatementMode::Select),
            Some("explain") => Some(StatementMode::Explain),
            Some("analyze") => Some(StatementMode::Analyze),
            _ => None,
        }
    {
        let Some(options) = SqlOptions::parse(flags) else {
            return usage_error();
        };
        return exit(run_sql(mode, options));
    }

    let mode = match args.as_slice() {
        [command] if command == "demo" => DemoMode::Written(JoinAlgorithm::NestedLoop),
        [command, flag, planner] if command == "demo" && flag == "--planner" => {
            match planner.to_str() {
                Some("greedy") => DemoMode::Greedy,
                Some("dp") => DemoMode::Dp,
                _ => return usage_error(),
            }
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

    exit(run_demo(mode))
}

fn exit(result: Result<(), Box<dyn std::error::Error>>) -> ExitCode {
    match result {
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
        DemoMode::Greedy | DemoMode::Dp => {
            let catalog = demo::load_catalog(&directory)?;
            let query = demo::query();
            let (name, (plan, report)) = if matches!(mode, DemoMode::Dp) {
                ("DP", execute_dp(&catalog, &query)?)
            } else {
                ("Greedy", execute_greedy(&catalog, &query)?)
            };
            write_estimates(&mut diagnostics, name, &plan)?;
            report
        }
    };
    write_result(io::stdout().lock(), &report.result)?;
    for (index, stats) in report.hash_joins.iter().enumerate() {
        let side = side_name(stats.build_side);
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

struct SqlOptions<'a> {
    query: &'a Path,
    catalog: &'a Path,
    planner: Planner,
}

impl<'a> SqlOptions<'a> {
    fn parse(flags: &'a [OsString]) -> Option<Self> {
        let (mut query, mut catalog, mut planner) = (None, None, None);
        for pair in flags.chunks(2) {
            let [flag, value] = pair else { return None };
            match flag.to_str() {
                Some("--query") if query.is_none() => query = Some(Path::new(value)),
                Some("--catalog") if catalog.is_none() => catalog = Some(Path::new(value)),
                Some("--planner") if planner.is_none() => {
                    planner = Some(match value.to_str()? {
                        "written" => Planner::Written,
                        "greedy" => Planner::Greedy,
                        "dp" => Planner::Dp,
                        _ => return None,
                    });
                }
                _ => return None,
            }
        }
        Some(Self {
            query: query?,
            catalog: catalog?,
            planner: planner.unwrap_or(Planner::Dp),
        })
    }
}

fn run_sql(mode: StatementMode, options: SqlOptions<'_>) -> Result<(), Box<dyn std::error::Error>> {
    let catalog = load_catalog(options.catalog)?;
    let input = fs::read_to_string(options.query).map_err(|source| {
        sql_join_optimizer::error::EngineError::Io {
            path: options.query.into(),
            source,
        }
    })?;
    let statement = sql::parse(&catalog, &input)?;
    let mode = match (mode, statement.mode) {
        (StatementMode::Select, declared) => declared,
        (requested, StatementMode::Select) => requested,
        (requested, declared) if requested == declared => requested,
        _ => return Err("SQL EXPLAIN mode conflicts with the CLI command".into()),
    };
    let plan = diagnostics::prepare(&catalog, &statement.query, options.planner)?;
    let output = io::stdout().lock();
    match mode {
        StatementMode::Select => write_result(output, &plan.run())?,
        StatementMode::Explain => write_plan(output, &plan, options.planner, None)?,
        StatementMode::Analyze => {
            let analysis = plan.analyze();
            write_plan(output, &plan, options.planner, Some(&analysis))?;
        }
    }
    Ok(())
}

fn write_plan(
    mut output: impl Write,
    plan: &PreparedQuery<'_>,
    planner: Planner,
    analysis: Option<&Analysis>,
) -> io::Result<()> {
    write_estimates(&mut output, &planner.to_string(), &plan.estimates)?;
    writeln!(output, "Planning time: {:.3} ms", ms(plan.planning_time))?;
    if let Some(analysis) = analysis {
        writeln!(
            output,
            "Execution time: {:.3} ms",
            ms(analysis.execution_time)
        )?;
    }
    writeln!(output, "Operators (execution order):")?;
    for (index, operator) in plan.operators.iter().enumerate() {
        write!(
            output,
            "{:indent$}{name}  estimated rows={rows:.2}",
            "",
            indent = 2 * operator.depth,
            name = operator.name,
            rows = operator.rows,
        )?;
        if let Some(analysis) = analysis {
            let actual = &analysis.operators[index];
            write!(
                output,
                ", actual rows={}, elapsed={:.3} ms",
                actual.rows,
                ms(actual.elapsed)
            )?;
            if let Some(hash) = actual.hash_join {
                write!(
                    output,
                    ", build={} ({}), probe={}",
                    hash.build_rows,
                    side_name(hash.build_side),
                    hash.probe_rows
                )?;
            }
        }
        writeln!(output)?;
    }
    output.flush()
}

fn ms(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn side_name(side: BuildSide) -> &'static str {
    match side {
        BuildSide::Left => "left",
        BuildSide::Right => "right",
    }
}

fn write_estimates(mut output: impl Write, planner: &str, plan: &PlanEstimate) -> io::Result<()> {
    let order = plan
        .scans
        .iter()
        .map(|scan| scan.alias.as_str())
        .collect::<Vec<_>>();
    writeln!(output, "{planner} join order: {}", order.join(" -> "))?;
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
