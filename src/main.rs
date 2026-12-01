use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use sql_join_optimizer::{QueryResult, data::Value, demo};

const USAGE: &str = "Usage: sql-join-optimizer demo";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [command] if command == "demo" => {
            let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo");
            let result = demo::run(&directory)
                .map_err(|error| error.to_string())
                .and_then(|result| {
                    write_result(io::stdout().lock(), &result).map_err(|error| error.to_string())
                });
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            }
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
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
