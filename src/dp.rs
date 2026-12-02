use crate::{
    cost::{CostModel, JoinOrder, Step},
    plan::{BoundColumn, BoundQuery, extension},
};

/// Maximum number of aliases allowed in a subset search.
pub const MAX_DP_TABLES: usize = 16;

#[derive(Clone, Copy)]
struct State {
    rows: f64,
    cost: f64,
    previous: Option<(usize, [BoundColumn; 2])>,
}

pub(crate) fn choose(query: &BoundQuery<'_>, model: &CostModel<'_>) -> JoinOrder {
    let count = query.sources.len();
    debug_assert!((1..=MAX_DP_TABLES).contains(&count));
    let mut best = vec![None; 1 << count];
    for source in 0..count {
        best[1 << source] = Some(State {
            rows: model.scan_rows(source),
            cost: model.scan_cost(source),
            previous: None,
        });
    }

    // Adding a bit always produces a larger mask, so prefix winners are
    // finalized before any of their outgoing transitions are scored.
    for mask in 1..best.len() {
        let Some(prefix) = best[mask] else { continue };
        for &edge in &query.edges {
            let Some(edge) = extension(edge, |source| mask & (1 << source) != 0) else {
                continue;
            };
            let right = edge[1].source;
            let expanded = mask | (1 << right);
            let incumbent = best[expanded];
            let rows = incumbent.map_or_else(
                || model.rows(|source| expanded & (1 << source) != 0),
                |state| state.rows,
            );
            let cost = model.extend_cost(prefix.cost, prefix.rows, right, rows);
            if incumbent.is_none_or(|state| cost < state.cost) {
                best[expanded] = Some(State {
                    rows,
                    cost,
                    previous: Some((mask, edge)),
                });
            }
        }
    }

    let mut mask = best.len() - 1;
    let mut steps = Vec::with_capacity(count - 1);
    loop {
        let state = best[mask].expect("the bound join graph is a connected tree");
        let Some((previous, edge)) = state.previous else {
            break;
        };
        steps.push(Step {
            edge,
            rows: state.rows,
            cost: state.cost,
        });
        mask = previous;
    }
    steps.reverse();
    JoinOrder {
        first: mask.trailing_zeros() as usize,
        steps,
    }
}
