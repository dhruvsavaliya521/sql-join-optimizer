use crate::{
    plan::{BoundColumn, BoundQuery},
    statistics::{self, TableStats},
};

/// A base scan and its local equality filters.
#[derive(Debug, PartialEq)]
pub struct ScanEstimate {
    pub alias: String,
    pub input_rows: usize,
    pub estimated_rows: f64,
    pub cost: f64,
}

/// Estimated output and cumulative work after one join.
#[derive(Debug, PartialEq)]
pub struct JoinEstimate {
    pub added_alias: String,
    pub estimated_rows: f64,
    pub cost: f64,
}

/// Scans appear in chosen join order. Costs are relative units of work.
#[derive(Debug, PartialEq)]
pub struct PlanEstimate {
    pub scans: Vec<ScanEstimate>,
    pub joins: Vec<JoinEstimate>,
    pub cost: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Step {
    pub edge: [BoundColumn; 2],
    pub rows: f64,
    pub cost: f64,
}

pub(crate) struct JoinOrder {
    pub first: usize,
    pub steps: Vec<Step>,
}

pub(crate) struct CostModel<'a> {
    query: &'a BoundQuery<'a>,
    stats: Vec<TableStats>,
    divisors: Vec<f64>,
}

impl<'a> CostModel<'a> {
    pub fn new(query: &'a BoundQuery<'a>) -> Self {
        let stats = statistics::collect(query);
        let divisors = query
            .edges
            .iter()
            .map(|&[a, b]| {
                stats[a.source]
                    .join_distinct(a.index)
                    .max(stats[b.source].join_distinct(b.index))
            })
            .collect();
        Self {
            query,
            stats,
            divisors,
        }
    }

    /// Multiply base counts and internal-edge selectivities in written source
    /// order so every path to the same subset gets the same floating-point rows.
    pub fn rows(&self, contains: impl Fn(usize) -> bool) -> f64 {
        let mut rows = 1.0_f64;
        for (source, stats) in self.stats.iter().enumerate() {
            if !contains(source) {
                continue;
            }
            if stats.filtered_rows == 0.0 {
                return 0.0;
            }
            let mut factor = stats.filtered_rows;
            if source > 0 && contains(self.query.edges[source - 1][0].source) {
                factor /= self.divisors[source - 1];
            }
            rows = (rows * factor).min(f64::MAX);
        }
        rows
    }

    pub fn scan_rows(&self, source: usize) -> f64 {
        self.stats[source].filtered_rows
    }

    pub fn scan_cost(&self, source: usize) -> f64 {
        self.stats[source].base_rows as f64
    }

    pub fn extend_cost(&self, cost: f64, left_rows: f64, right: usize, output_rows: f64) -> f64 {
        let join_work = left_rows + self.scan_rows(right) + output_rows;
        (cost + self.scan_cost(right) + join_work).min(f64::MAX)
    }

    pub fn fixed_order(&self, first: usize, edges: &[[BoundColumn; 2]]) -> JoinOrder {
        let mut included = vec![false; self.stats.len()];
        included[first] = true;
        let mut previous_rows = self.scan_rows(first);
        let mut cost = self.scan_cost(first);
        let steps = edges
            .iter()
            .map(|&edge| {
                let added = edge[1].source;
                included[added] = true;
                let rows = self.rows(|source| included[source]);
                cost = self.extend_cost(cost, previous_rows, added, rows);
                previous_rows = rows;
                Step { edge, rows, cost }
            })
            .collect();
        JoinOrder { first, steps }
    }

    pub fn summarize(&self, order: &JoinOrder) -> PlanEstimate {
        let scans = std::iter::once(order.first)
            .chain(order.steps.iter().map(|step| step.edge[1].source))
            .map(|source| ScanEstimate {
                alias: self.query.sources[source].alias.into(),
                input_rows: self.stats[source].base_rows,
                estimated_rows: self.scan_rows(source),
                cost: self.scan_cost(source),
            })
            .collect();
        let joins = order
            .steps
            .iter()
            .map(|step| JoinEstimate {
                added_alias: self.query.sources[step.edge[1].source].alias.into(),
                estimated_rows: step.rows,
                cost: step.cost,
            })
            .collect();
        let cost = order
            .steps
            .last()
            .map_or_else(|| self.scan_cost(order.first), |step| step.cost);
        PlanEstimate { scans, joins, cost }
    }
}
