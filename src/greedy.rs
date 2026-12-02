use crate::{
    cost::{CostModel, JoinOrder, Step},
    plan::{BoundQuery, extension},
};

pub(crate) fn choose(query: &BoundQuery<'_>, model: &CostModel<'_>) -> JoinOrder {
    // Initial orientations have identical costs. Binding orders endpoints by
    // their original source positions, which also gives the tie-break order.
    let first_pair = query
        .edges
        .iter()
        .map(|&edge| {
            let [left, right] = edge;
            let rows = model.rows(|source| source == left.source || source == right.source);
            let cost = model.extend_cost(
                model.scan_cost(left.source),
                model.scan_rows(left.source),
                right.source,
                rows,
            );
            Step { edge, rows, cost }
        })
        .min_by(|a, b| {
            a.cost
                .total_cmp(&b.cost)
                .then_with(|| a.edge[0].source.cmp(&b.edge[0].source))
                .then_with(|| a.edge[1].source.cmp(&b.edge[1].source))
        });

    let first = first_pair.map_or(0, |pair| pair.edge[0].source);
    let mut steps = Vec::with_capacity(query.edges.len());
    let mut included = vec![false; query.sources.len()];
    included[first] = true;
    let mut next = first_pair;
    while let Some(step) = next {
        included[step.edge[1].source] = true;
        steps.push(step);
        next = query
            .edges
            .iter()
            .filter_map(|&edge| {
                let edge = extension(edge, |source| included[source])?;
                let right = edge[1].source;
                let rows = model.rows(|source| included[source] || source == right);
                let cost = model.extend_cost(step.cost, step.rows, right, rows);
                Some(Step { edge, rows, cost })
            })
            .min_by(|a, b| {
                a.cost
                    .total_cmp(&b.cost)
                    .then_with(|| a.edge[1].source.cmp(&b.edge[1].source))
            });
    }

    debug_assert_eq!(steps.len(), query.edges.len());
    JoinOrder { first, steps }
}
