//! Plan a query once and optionally execute it with per-operator metrics.

use std::{
    fmt,
    time::{Duration, Instant},
};

pub use crate::executor::OperatorActual;
use crate::{
    JoinAlgorithm, PlanEstimate, QueryResult, check_dp_limit,
    cost::CostModel,
    data::Catalog,
    dp,
    error::EngineError,
    executor::Executor,
    greedy,
    plan::{self, BoundQuery, Plan, extension},
    query::Query,
    query_result,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Planner {
    Written,
    Greedy,
    Dp,
}

impl fmt::Display for Planner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Written => "written",
            Self::Greedy => "greedy",
            Self::Dp => "dp",
        })
    }
}

#[derive(Debug)]
pub struct OperatorEstimate {
    pub name: String,
    pub rows: f64,
    pub depth: usize,
}

pub struct PreparedQuery<'a> {
    plan: Plan<'a>,
    query: &'a Query,
    pub estimates: PlanEstimate,
    /// Children precede parents, in execution order.
    pub operators: Vec<OperatorEstimate>,
    pub planning_time: Duration,
}

pub struct Analysis {
    pub result: QueryResult,
    /// Metrics in the same execution order as the prepared operators.
    pub operators: Vec<OperatorActual>,
    pub execution_time: Duration,
}

pub fn prepare<'a>(
    catalog: &'a Catalog,
    query: &'a Query,
    planner: Planner,
) -> Result<PreparedQuery<'a>, EngineError> {
    prepare_choice(catalog, query, OrderChoice::Planner(planner))
}

/// Plan a specified left-deep alias order using the same cost model as the
/// optimizers. Every alias must occur exactly once in a connected prefix.
pub fn prepare_in_order<'a>(
    catalog: &'a Catalog,
    query: &'a Query,
    aliases: &[&str],
) -> Result<PreparedQuery<'a>, EngineError> {
    prepare_choice(catalog, query, OrderChoice::Aliases(aliases))
}

enum OrderChoice<'a> {
    Planner(Planner),
    Aliases(&'a [&'a str]),
}

fn prepare_choice<'a>(
    catalog: &'a Catalog,
    query: &'a Query,
    choice: OrderChoice<'_>,
) -> Result<PreparedQuery<'a>, EngineError> {
    let started = Instant::now();
    let bound = plan::bind(catalog, query)?;
    if matches!(choice, OrderChoice::Planner(Planner::Dp)) {
        check_dp_limit(&bound)?;
    }
    let model = CostModel::new(&bound);
    let order = match choice {
        OrderChoice::Planner(Planner::Written) => model.fixed_order(0, &bound.edges),
        OrderChoice::Planner(Planner::Greedy) => greedy::choose(&bound, &model),
        OrderChoice::Planner(Planner::Dp) => dp::choose(&bound, &model),
        OrderChoice::Aliases(aliases) => {
            let (first, edges) = validate_order(&bound, aliases)?;
            model.fixed_order(first, &edges)
        }
    };
    let edges: Vec<_> = order.steps.iter().map(|step| step.edge).collect();
    let plan = bound.physical_plan(order.first, &edges, JoinAlgorithm::Hash, true);
    let estimates = model.summarize(&order);
    let mut operators = Vec::new();
    let mut joins = estimates.joins.iter();
    describe(&plan, 0, &estimates, &mut joins, &mut operators);
    Ok(PreparedQuery {
        plan,
        query,
        estimates,
        operators,
        planning_time: started.elapsed(),
    })
}

fn validate_order(
    bound: &BoundQuery<'_>,
    aliases: &[&str],
) -> Result<(usize, Vec<[plan::BoundColumn; 2]>), EngineError> {
    if aliases.len() != bound.sources.len() {
        return Err(EngineError::InvalidOrder(
            "include each table alias exactly once".into(),
        ));
    }
    let lookup = |alias| {
        bound
            .sources
            .iter()
            .position(|source| source.alias == alias)
            .ok_or_else(|| EngineError::InvalidOrder(format!("unknown alias {alias:?}")))
    };
    let first = lookup(aliases[0])?;
    let mut included = vec![false; bound.sources.len()];
    included[first] = true;
    let mut edges = Vec::with_capacity(bound.edges.len());
    for &alias in &aliases[1..] {
        let right = lookup(alias)?;
        if included[right] {
            return Err(EngineError::InvalidOrder(format!(
                "duplicate alias {alias:?}"
            )));
        }
        let edge = bound
            .edges
            .iter()
            .filter_map(|&edge| extension(edge, |source| included[source]))
            .find(|edge| edge[1].source == right)
            .ok_or_else(|| {
                EngineError::InvalidOrder(format!("alias {alias:?} has no join to the prefix"))
            })?;
        edges.push(edge);
        included[right] = true;
    }
    Ok((first, edges))
}

impl PreparedQuery<'_> {
    pub fn run(&self) -> QueryResult {
        let rows = Executor::default().execute(&self.plan);
        query_result(self.query, rows)
    }

    pub fn analyze(&self) -> Analysis {
        let started = Instant::now();
        let mut executor = Executor {
            profile: Some(Vec::with_capacity(self.operators.len())),
            ..Executor::default()
        };
        let rows = executor.execute(&self.plan);
        let result = query_result(self.query, rows);
        let execution_time = started.elapsed();
        let operators = executor.profile.unwrap();
        debug_assert_eq!(self.operators.len(), operators.len());
        Analysis {
            result,
            operators,
            execution_time,
        }
    }
}

fn describe(
    plan: &Plan<'_>,
    depth: usize,
    estimates: &PlanEstimate,
    joins: &mut std::slice::Iter<'_, crate::JoinEstimate>,
    operators: &mut Vec<OperatorEstimate>,
) -> f64 {
    let (name, rows) = match plan {
        Plan::Scan { table, alias } => (format!("Scan {alias}"), table.rows().len() as f64),
        Plan::Filter { input, predicates } => {
            describe(input, depth + 1, estimates, joins, operators);
            let Plan::Scan { alias, .. } = input.as_ref() else {
                unreachable!("diagnostic plans push filters to base scans");
            };
            let base = estimates
                .scans
                .iter()
                .find(|scan| scan.alias == *alias)
                .unwrap();
            (
                format!("Filter {alias} ({} predicates)", predicates.len()),
                base.estimated_rows,
            )
        }
        Plan::Join { left, right, .. } => {
            describe(left, depth + 1, estimates, joins, operators);
            describe(right, depth + 1, estimates, joins, operators);
            let join = joins.next().expect("each physical join has a costed step");
            (
                format!("Hash Join (add {})", join.added_alias),
                join.estimated_rows,
            )
        }
        Plan::Project { input, .. } => {
            let rows = describe(input, depth + 1, estimates, joins, operators);
            ("Project".into(), rows)
        }
    };
    operators.push(OperatorEstimate { name, rows, depth });
    rows
}
