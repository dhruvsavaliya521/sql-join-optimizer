use std::{fmt, io, path::PathBuf};

use crate::{data::DataType, query::ColumnRef};

#[derive(Debug, PartialEq, Eq)]
pub enum CsvProblem {
    MissingHeader,
    HeaderMismatch {
        expected: Vec<String>,
        found: Vec<String>,
    },
    InvalidQuoting(&'static str),
    InvalidUtf8 {
        field: usize,
    },
    RowWidth {
        expected: usize,
        found: usize,
    },
    InvalidInteger {
        column: String,
        value: String,
    },
}

impl fmt::Display for CsvProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHeader => formatter.write_str("missing header"),
            Self::HeaderMismatch { expected, found } => {
                write!(formatter, "expected header {expected:?}, found {found:?}")
            }
            Self::InvalidQuoting(reason) => formatter.write_str(reason),
            Self::InvalidUtf8 { field } => {
                write!(formatter, "field {field} contains invalid UTF-8")
            }
            Self::RowWidth { expected, found } => {
                write!(formatter, "expected {expected} fields, found {found}")
            }
            Self::InvalidInteger { column, value } => {
                write!(
                    formatter,
                    "column {column:?} expects Int64, found {value:?}"
                )
            }
        }
    }
}

#[derive(Debug)]
pub enum EngineError {
    Sql {
        offset: usize,
        reason: String,
    },
    Catalog {
        path: PathBuf,
        line: usize,
        reason: String,
    },
    Io {
        path: PathBuf,
        source: io::Error,
    },
    Csv {
        path: PathBuf,
        row: usize,
        problem: CsvProblem,
    },
    InvalidSchema(String),
    RowWidth {
        row: usize,
        expected: usize,
        found: usize,
    },
    RowType {
        row: usize,
        column: String,
        expected: DataType,
        found: DataType,
    },
    DuplicateTable(String),
    UnknownTable(String),
    InvalidAlias,
    DuplicateAlias(String),
    UnknownColumn(ColumnRef),
    InvalidJoin(String),
    TypeMismatch {
        column: ColumnRef,
        expected: DataType,
        found: DataType,
    },
    EmptyProjection,
    InvalidOrder(String),
    DpTableLimit {
        found: usize,
        limit: usize,
    },
}

impl fmt::Display for EngineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sql { offset, reason } => write!(formatter, "SQL at byte {offset}: {reason}"),
            Self::Catalog { path, line, reason } => {
                write!(formatter, "{}:{line}: {reason}", path.display())
            }
            Self::Io { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::Csv { path, row, problem } => {
                write!(formatter, "{}: row {row}: {problem}", path.display())
            }
            Self::InvalidSchema(reason) => write!(formatter, "invalid schema: {reason}"),
            Self::RowWidth {
                row,
                expected,
                found,
            } => {
                write!(
                    formatter,
                    "row {row}: expected {expected} cells, found {found}"
                )
            }
            Self::RowType {
                row,
                column,
                expected,
                found,
            } => {
                write!(
                    formatter,
                    "row {row}, column {column:?}: expected {expected}, found {found}"
                )
            }
            Self::DuplicateTable(table) => {
                write!(formatter, "table {table:?} is already registered")
            }
            Self::UnknownTable(table) => write!(formatter, "unknown table {table:?}"),
            Self::InvalidAlias => formatter.write_str("table aliases must be nonempty"),
            Self::DuplicateAlias(alias) => write!(formatter, "duplicate table alias {alias:?}"),
            Self::UnknownColumn(column) => write!(formatter, "unknown column {column}"),
            Self::InvalidJoin(alias) => write!(
                formatter,
                "join for {alias:?} must connect its new source to a preceding source"
            ),
            Self::TypeMismatch {
                column,
                expected,
                found,
            } => {
                write!(
                    formatter,
                    "column {column}: expected {expected}, found {found}"
                )
            }
            Self::DpTableLimit { found, limit } => write!(
                formatter,
                "dynamic-programming planner supports up to {limit} table aliases, found {found}"
            ),
            Self::InvalidOrder(reason) => write!(formatter, "invalid join order: {reason}"),
            Self::EmptyProjection => {
                formatter.write_str("projection must contain at least one column")
            }
        }
    }
}

impl std::error::Error for EngineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
