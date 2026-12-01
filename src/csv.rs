use std::{fs, path::Path};

use crate::{
    data::{DataType, Schema, Table, Value},
    error::{CsvProblem, EngineError},
};

/// Loads a header-first CSV file using the given schema's names, order, and types.
pub fn load_csv(path: impl AsRef<Path>, schema: Schema) -> Result<Table, EngineError> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|source| EngineError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut records = Records {
        remaining: bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes),
        line: 1,
    };
    let error = |row, problem| EngineError::Csv {
        path: path.to_path_buf(),
        row,
        problem,
    };

    let expected: Vec<_> = schema.columns().iter().map(|c| c.name.clone()).collect();
    let header = records
        .next_record()
        .map_err(|problem| error(1, problem))?
        .ok_or_else(|| error(1, CsvProblem::MissingHeader))?;
    if header != expected {
        return Err(error(
            1,
            CsvProblem::HeaderMismatch {
                expected,
                found: header,
            },
        ));
    }

    let mut rows = Vec::new();
    loop {
        let row = records.line;
        let Some(fields) = records
            .next_record()
            .map_err(|problem| error(row, problem))?
        else {
            break;
        };
        if fields.len() != schema.columns().len() {
            return Err(error(
                row,
                CsvProblem::RowWidth {
                    expected: schema.columns().len(),
                    found: fields.len(),
                },
            ));
        }
        let values = fields
            .into_iter()
            .zip(schema.columns())
            .map(|(field, column)| match column.data_type {
                DataType::Text => Ok(Value::Text(field)),
                DataType::Int64 => field.parse::<i64>().map(Value::Int64).map_err(|_| {
                    error(
                        row,
                        CsvProblem::InvalidInteger {
                            column: column.name.clone(),
                            value: field,
                        },
                    )
                }),
            })
            .collect::<Result<Vec<_>, _>>()?;
        rows.push(values);
    }
    Table::new(schema, rows)
}

// The cursor stays at the next unconsumed byte. The line counter advances for
// physical newlines, including those preserved inside a quoted field.
struct Records<'a> {
    remaining: &'a [u8],
    line: usize,
}

impl Records<'_> {
    fn next_record(&mut self) -> Result<Option<Vec<String>>, CsvProblem> {
        if self.remaining.is_empty() {
            return Ok(None);
        }
        let mut fields = Vec::new();
        loop {
            let bytes = if self.remaining.first() == Some(&b'"') {
                self.quoted_field()?
            } else {
                self.unquoted_field()?
            };
            fields.push(
                String::from_utf8(bytes).map_err(|_| CsvProblem::InvalidUtf8 {
                    field: fields.len() + 1,
                })?,
            );
            match self.remaining {
                [b',', rest @ ..] => self.remaining = rest,
                [b'\r' | b'\n', ..] => {
                    self.consume_newline();
                    return Ok(Some(fields));
                }
                [] => return Ok(Some(fields)),
                _ => {
                    return Err(CsvProblem::InvalidQuoting(
                        "unexpected byte after closing quote",
                    ));
                }
            }
        }
    }

    fn unquoted_field(&mut self) -> Result<Vec<u8>, CsvProblem> {
        let end = self
            .remaining
            .iter()
            .position(|byte| matches!(byte, b',' | b'\r' | b'\n' | b'"'))
            .unwrap_or(self.remaining.len());
        let (field, remaining) = self.remaining.split_at(end);
        if remaining.first() == Some(&b'"') {
            return Err(CsvProblem::InvalidQuoting("quote in unquoted field"));
        }
        self.remaining = remaining;
        Ok(field.to_vec())
    }

    fn quoted_field(&mut self) -> Result<Vec<u8>, CsvProblem> {
        self.remaining = &self.remaining[1..];
        let mut field = Vec::new();
        loop {
            match self.remaining {
                [b'"', b'"', rest @ ..] => {
                    field.push(b'"');
                    self.remaining = rest;
                }
                [b'"', rest @ ..] => {
                    self.remaining = rest;
                    return Ok(field);
                }
                [b'\r' | b'\n', ..] => field.extend_from_slice(self.consume_newline()),
                [byte, rest @ ..] => {
                    field.push(*byte);
                    self.remaining = rest;
                }
                [] => return Err(CsvProblem::InvalidQuoting("unterminated quoted field")),
            }
        }
    }

    fn consume_newline(&mut self) -> &[u8] {
        let width = if self.remaining.starts_with(b"\r\n") {
            2
        } else {
            1
        };
        let (newline, remaining) = self.remaining.split_at(width);
        self.remaining = remaining;
        self.line += 1;
        newline
    }
}
