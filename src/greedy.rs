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
pub struct GreedyPlan {
    pub scans: Vec<ScanEstimate>,
    pub joins: Vec<JoinEstimate>,
    pub cost: f64,
}

#[derive(Clone, Copy)]
struct Candidate {
    edge: [BoundColumn; 2],
    rows: f64,
    cost: f64,
}

pub(crate) fn choose(query: &BoundQuery<'_>) -> (usize, Vec<[BoundColumn; 2]>, GreedyPlan) {
    let stats = statistics::collect(query);
    let mut order = Vec::with_capacity(stats.len());
    let mut edges = Vec::with_capacity(query.edges.len());
    let mut joins = Vec::with_capacity(query.edges.len());

    // Initial orientations have identical costs. Binding orders endpoints by
    // their original source positions, which also gives the tie-break order.
    let first_pair = query
        .edges
        .iter()
        .map(|&edge| {
            let left = &stats[edge[0].source];
            let right = &stats[edge[1].source];
            score(
                edge,
                left.filtered_rows,
                left.base_rows as f64,
                right,
                &stats,
            )
        })
        .min_by(|a, b| {
            a.cost
                .total_cmp(&b.cost)
                .then_with(|| a.edge[0].source.cmp(&b.edge[0].source))
                .then_with(|| a.edge[1].source.cmp(&b.edge[1].source))
        });
    let first = first_pair.map_or(0, |pair| pair.edge[0].source);
    let mut included = vec![false; stats.len()];
    included[first] = true;
    order.push(first);
    let mut cost = stats[first].base_rows as f64;
    let mut next = first_pair;

    while let Some(candidate) = next {
        let added = candidate.edge[1].source;
        included[added] = true;
        order.push(added);
        edges.push(candidate.edge);
        let rows = candidate.rows;
        cost = candidate.cost;
        joins.push(JoinEstimate {
            added_alias: query.sources[added].alias.into(),
            estimated_rows: rows,
            cost,
        });

        next = query
            .edges
            .iter()
            .filter_map(|&[a, b]| {
                let edge = match (included[a.source], included[b.source]) {
                    (true, false) => [a, b],
                    (false, true) => [b, a],
                    _ => return None,
                };
                Some(score(edge, rows, cost, &stats[edge[1].source], &stats))
            })
            .min_by(|a, b| {
                a.cost
                    .total_cmp(&b.cost)
                    .then_with(|| a.edge[1].source.cmp(&b.edge[1].source))
            });
    }

    // The binder requires exactly one edge from every added source to a
    // previous source, so every valid input is a connected tree.
    debug_assert_eq!(order.len(), stats.len());
    let scans = order
        .into_iter()
        .map(|source| ScanEstimate {
            alias: query.sources[source].alias.into(),
            input_rows: stats[source].base_rows,
            estimated_rows: stats[source].filtered_rows,
            cost: stats[source].base_rows as f64,
        })
        .collect();

    (first, edges, GreedyPlan { scans, joins, cost })
}

fn score(
    edge: [BoundColumn; 2],
    left_rows: f64,
    left_cost: f64,
    right: &TableStats,
    stats: &[TableStats],
) -> Candidate {
    let [left_key, right_key] = edge;
    let right_rows = right.filtered_rows;
    let rows = if left_rows == 0.0 || right_rows == 0.0 {
        0.0
    } else {
        let left_distinct = stats[left_key.source].join_distinct(left_key.index, left_rows);
        let right_distinct = right.join_distinct(right_key.index, right_rows);
        (left_rows * (right_rows / left_distinct.max(right_distinct))).min(f64::MAX)
    };
    let cost = (left_cost + right.base_rows as f64 + left_rows + right_rows + rows).min(f64::MAX);
    Candidate { edge, rows, cost }
}
