//! In-memory relational query execution using typed tables and a written-order plan.

mod csv;
pub mod data;
pub mod demo;
pub mod error;
mod executor;
mod plan;
pub mod query;

pub use csv::load_csv;

use data::{Catalog, Value};
use error::EngineError;
use query::Query;

/// A materialized result. Rows preserve SQL bag semantics, with unspecified ordering.
#[derive(Debug, PartialEq, Eq)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

/// Binds and type-checks a query, then executes it in written join order.
pub fn execute(catalog: &Catalog, query: &Query) -> Result<QueryResult, EngineError> {
    let plan = plan::bind(catalog, query)?;
    Ok(QueryResult {
        columns: query
            .projection
            .iter()
            .map(|column| column.name.clone())
            .collect(),
        rows: executor::execute(&plan),
    })
}
