//! In-memory relational query execution with typed tables and join planning.

pub mod catalog_file;
mod cost;
mod csv;
pub mod data;
pub mod demo;
pub mod diagnostics;
mod dp;
pub mod error;
mod executor;
mod greedy;
mod hash_join;
mod plan;
pub mod query;
pub mod sql;
mod statistics;

pub use cost::{JoinEstimate, PlanEstimate, ScanEstimate};
pub use csv::load_csv;
pub use dp::MAX_DP_TABLES;

/// Estimated plan returned by the greedy planner.
pub type GreedyPlan = PlanEstimate;

use cost::CostModel;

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    let model = CostModel::new(&bound);
    let order = greedy::choose(&bound, &model);
    Ok(run_join_order(query, &bound, &model, order))
}

/// Execute a minimum estimated-cost connected left-deep plan for this cost model.
pub fn execute_dp(
    catalog: &Catalog,
    query: &Query,
) -> Result<(PlanEstimate, ExecutionReport), EngineError> {
    let bound = plan::bind(catalog, query)?;
    check_dp_limit(&bound)?;
    let model = CostModel::new(&bound);
    let order = dp::choose(&bound, &model);
    Ok(run_join_order(query, &bound, &model, order))
}

fn check_dp_limit(bound: &plan::BoundQuery<'_>) -> Result<(), EngineError> {
    if bound.sources.len() > MAX_DP_TABLES {
        return Err(EngineError::DpTableLimit {
            found: bound.sources.len(),
            limit: MAX_DP_TABLES,
        });
    }
    Ok(())
}

fn run_join_order(
    query: &Query,
    bound: &plan::BoundQuery<'_>,
    model: &CostModel<'_>,
    order: cost::JoinOrder,
) -> (PlanEstimate, ExecutionReport) {
    let edges: Vec<_> = order.steps.iter().map(|step| step.edge).collect();
    let plan = bound.physical_plan(order.first, &edges, JoinAlgorithm::Hash, true);
    (model.summarize(&order), run_plan(query, &plan))
}

fn run_plan(query: &Query, plan: &plan::Plan<'_>) -> ExecutionReport {
    let mut executor = executor::Executor::default();
    let result = query_result(query, executor.execute(plan));
    ExecutionReport {
        result,
        hash_joins: executor.hash_joins,
    }
}

fn query_result(query: &Query, rows: Vec<Vec<Value>>) -> QueryResult {
    QueryResult {
        columns: query
            .projection
            .iter()
            .map(|column| column.name.clone())
            .collect(),
        rows,
    }
}
