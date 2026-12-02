use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use sql_join_optimizer::{BuildSide, JoinAlgorithm, QueryResult, data::Value, demo};

const USAGE: &str = "Usage: sql-join-optimizer demo [--join nested-loop|hash]";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let algorithm = match args.as_slice() {
        [command] if command == "demo" => JoinAlgorithm::NestedLoop,
        [command, flag, algorithm] if command == "demo" && flag == "--join" => {
            match algorithm.to_str() {
                Some("nested-loop") => JoinAlgorithm::NestedLoop,
                Some("hash") => JoinAlgorithm::Hash,
                _ => return usage_error(),
            }
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => return usage_error(),
    };

    match run_demo(algorithm) {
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

fn run_demo(algorithm: JoinAlgorithm) -> Result<(), Box<dyn std::error::Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo");
    let report = demo::run_with_algorithm(&directory, algorithm)?;
    write_result(io::stdout().lock(), &report.result)?;

    let mut diagnostics = io::stderr().lock();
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
