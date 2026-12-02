//! The deterministic three-table example used by the CLI and tests.

use std::path::Path;

use crate::{
    ExecutionReport, JoinAlgorithm, QueryResult,
    data::{Catalog, Column, DataType, Schema, Value},
    error::EngineError,
    execute_with_algorithm, load_csv,
    query::{ColumnRef, Filter, Join, Query, Source},
};

/// Loads the three synthetic CSV inputs from the supplied directory.
pub fn load_catalog(directory: &Path) -> Result<Catalog, EngineError> {
    use DataType::{Int64, Text};

    let mut catalog = Catalog::default();
    for (table, columns) in [
        (
            "appointments",
            vec![("id", Int64), ("patient_id", Int64), ("doctor_id", Int64)],
        ),
        ("patients", vec![("id", Int64), ("name", Text)]),
        ("doctors", vec![("id", Int64), ("specialty", Text)]),
    ] {
        let schema = Schema::new(
            columns
                .into_iter()
                .map(|(name, data_type)| Column::new(name, data_type))
                .collect(),
        )?;
        catalog.insert(
            table,
            load_csv(directory.join(format!("{table}.csv")), schema)?,
        )?;
    }
    Ok(catalog)
}

pub fn query() -> Query {
    Query {
        from: Source::new("appointments", "a"),
        joins: vec![
            Join {
                source: Source::new("patients", "p"),
                left: ColumnRef::new("a", "patient_id"),
                right: ColumnRef::new("p", "id"),
            },
            Join {
                source: Source::new("doctors", "d"),
                left: ColumnRef::new("a", "doctor_id"),
                right: ColumnRef::new("d", "id"),
            },
        ],
        filters: vec![Filter {
            column: ColumnRef::new("d", "specialty"),
            literal: Value::Text("Cardiology".into()),
        }],
        projection: vec![ColumnRef::new("p", "name")],
    }
}

pub fn run(directory: &Path) -> Result<QueryResult, EngineError> {
    Ok(run_with_algorithm(directory, JoinAlgorithm::NestedLoop)?.result)
}

pub fn run_with_algorithm(
    directory: &Path,
    algorithm: JoinAlgorithm,
) -> Result<ExecutionReport, EngineError> {
    execute_with_algorithm(&load_catalog(directory)?, &query(), algorithm)
}
