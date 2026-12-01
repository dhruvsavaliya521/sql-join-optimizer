use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use sql_join_optimizer::{
    data::{Column, DataType, Schema, Value},
    error::{CsvProblem, EngineError},
    load_csv,
};

#[test]
fn loads_quoted_utf8_with_commas_quotes_and_physical_newlines() {
    let input = TestFile::new(
        "\u{feff}\"id\",label\r\n-9223372036854775808,\"Jiří, \"\"JJ\"\"\r\nline two\"\r\n9223372036854775807,"
            .as_bytes(),
    );
    let table = load_csv(&input.path, schema()).unwrap();
    assert_eq!(
        table.rows(),
        [
            vec![
                Value::Int64(i64::MIN),
                Value::Text("Jiří, \"JJ\"\r\nline two".into())
            ],
            vec![Value::Int64(i64::MAX), Value::Text(String::new())],
        ]
    );
}

#[test]
fn header_only_csv_is_an_empty_table() {
    let input = TestFile::new(b"id,label\n");
    let table = load_csv(&input.path, schema()).unwrap();
    assert!(table.rows().is_empty());
    assert_eq!(table.schema().columns().len(), 2);
}

#[test]
fn malformed_csv_carries_the_file_and_physical_record_start() {
    let cases: &[(&[u8], usize, CsvProblem)] = &[
        (b"", 1, CsvProblem::MissingHeader),
        (
            b"label,id\n",
            1,
            CsvProblem::HeaderMismatch {
                expected: vec!["id".into(), "label".into()],
                found: vec!["label".into(), "id".into()],
            },
        ),
        (
            b"id,label\n1",
            2,
            CsvProblem::RowWidth {
                expected: 2,
                found: 1,
            },
        ),
        (
            b"id,label\n1,a,",
            2,
            CsvProblem::RowWidth {
                expected: 2,
                found: 3,
            },
        ),
        (
            b"id,label\r\n1,\"inner\r\nline\"\r\n9223372036854775808,toolarge",
            4,
            CsvProblem::InvalidInteger {
                column: "id".into(),
                value: "9223372036854775808".into(),
            },
        ),
        (
            b"id,label\n1,\"unterminated\n",
            2,
            CsvProblem::InvalidQuoting("unterminated quoted field"),
        ),
        (
            b"id,label\n1,\"closed\"x",
            2,
            CsvProblem::InvalidQuoting("unexpected byte after closing quote"),
        ),
        (
            b"id,label\n1,inva\"lid",
            2,
            CsvProblem::InvalidQuoting("quote in unquoted field"),
        ),
        (b"id,label\n1,\xff", 2, CsvProblem::InvalidUtf8 { field: 2 }),
    ];
    for (bytes, expected_row, expected_problem) in cases {
        let input = TestFile::new(bytes);
        let error = load_csv(&input.path, schema()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("{}: row {expected_row}", input.path.display()))
        );
        match error {
            EngineError::Csv { path, row, problem } => {
                assert_eq!(path, input.path);
                assert_eq!(row, *expected_row);
                assert_eq!(&problem, expected_problem);
            }
            error => panic!("expected CSV error, got {error:?}"),
        }
    }
}

fn schema() -> Schema {
    Schema::new(vec![
        Column::new("id", DataType::Int64),
        Column::new("label", DataType::Text),
    ])
    .unwrap()
}

struct TestFile {
    path: PathBuf,
}

impl TestFile {
    fn new(bytes: &[u8]) -> Self {
        use std::io::Write;

        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let mut path = std::env::temp_dir();
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            path.push(format!(
                "sql-join-optimizer-{}-{id}.csv",
                std::process::id()
            ));
            match fs::File::create_new(&path) {
                Ok(mut file) => {
                    let input = Self { path };
                    file.write_all(bytes).unwrap();
                    return input;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    path.pop();
                }
                Err(error) => panic!("could not create test CSV: {error}"),
            }
        }
    }
}

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
