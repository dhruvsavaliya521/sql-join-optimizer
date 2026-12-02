//! In-memory relational query execution with typed tables and join planning.

mod csv;
pub mod data;
pub mod demo;
pub mod error;
mod executor;
mod greedy;
mod hash_join;
mod plan;
pub mod query;
mod statistics;

pub use csv::load_csv;
pub use greedy::{GreedyPlan, JoinEstimate, ScanEstimate};

use data::{Catalog, Value};
use error::EngineError;
use query::Query;

/// A materialized result. Rows preserve SQL bag semantics, with unspecified ordering.
#[derive(Debug, PartialEq, Eq)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

/// Physical join algorithm for a written-order query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinAlgorithm {
    NestedLoop,
    Hash,
}

/// Which logical input supplied the rows indexed by the hash join.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildSide {
    Left,
    Right,
}

/// Actual row counts from one hash join, before any parent operator runs.
#[derive(Debug, PartialEq, Eq)]
pub struct HashJoinStats {
    pub build_side: BuildSide,
    pub build_rows: usize,
    pub probe_rows: usize,
    pub output_rows: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ExecutionReport {
    pub result: QueryResult,
    /// Hash joins in execution order.
    pub hash_joins: Vec<HashJoinStats>,
}

/// Binds and type-checks a query, then executes it in written join order.
/// Uses the nested-loop reference algorithm.
pub fn execute(catalog: &Catalog, query: &Query) -> Result<QueryResult, EngineError> {
    Ok(execute_with_algorithm(catalog, query, JoinAlgorithm::NestedLoop)?.result)
}

/// Runs the same written order with the selected algorithm and reports hash join work.
pub fn execute_with_algorithm(
    catalog: &Catalog,
    query: &Query,
    algorithm: JoinAlgorithm,
) -> Result<ExecutionReport, EngineError> {
    let bound = plan::bind(catalog, query)?;
    let plan = bound.physical_plan(0, &bound.edges, algorithm, false);
    Ok(run_plan(query, &plan))
}

/// Estimate and execute a connected left-deep plan chosen by greedy search.
pub fn execute_greedy(
    catalog: &Catalog,
    query: &Query,
) -> Result<(GreedyPlan, ExecutionReport), EngineError> {
    let bound = plan::bind(catalog, query)?;
    let (first, edges, estimates) = greedy::choose(&bound);
    let plan = bound.physical_plan(first, &edges, JoinAlgorithm::Hash, true);
    Ok((estimates, run_plan(query, &plan)))
}

fn run_plan(query: &Query, plan: &plan::Plan<'_>) -> ExecutionReport {
    let mut hash_joins = Vec::new();
    let rows = executor::execute(plan, &mut hash_joins);
    ExecutionReport {
        result: QueryResult {
            columns: query
                .projection
                .iter()
                .map(|column| column.name.clone())
                .collect(),
            rows,
        },
        hash_joins,
    }
}
