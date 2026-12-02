use std::{collections::HashMap, process::Command};

use sql_join_optimizer::{
    MAX_DP_TABLES,
    data::{Catalog, Column, DataType, Schema, Table, Value},
    error::EngineError,
    execute, execute_dp, execute_greedy,
    query::{ColumnRef, Join, Query, Source},
};

#[test]
fn dp_matches_exhaustive_search_on_small_trees() {
    let chain = [(0, 1), (1, 2), (2, 3)];
    let star = [(0, 1), (0, 2), (0, 3)];
    let natural = [0, 1, 2, 3];
    type Fixture<'a> = (&'a [&'a [i64]], &'a [(usize, usize)]);
    let cases: &[Fixture<'_>] = &[
        (&[&[1], &[1], &[1, 2], &[1]], &chain),
        (&[&[1, 1, 2, 2], &[1, 1], &[1, 2], &[2, 2]], &star),
        (&[&[1], &[], &[1, 2], &[1]], &chain),
    ];
    let orders = permutations(&natural);
    assert_eq!(orders.len(), 24);

    for &(keys, graph) in cases {
        let catalog = catalog(keys);
        let original = for_order(&natural, graph).unwrap();
        let (plan, execution) = execute_dp(&catalog, &original).unwrap();
        let expected = multiset(execution.result.rows);
        let exhaustive = orders
            .iter()
            .filter_map(|order| {
                let query = for_order(order, graph)?;
                let alternative = execute(&catalog, &query).unwrap();
                assert_eq!(alternative.columns, execution.result.columns);
                assert_eq!(multiset(alternative.rows), expected, "{order:?}");
                Some(estimated_cost(order, keys, graph))
            })
            .min_by(f64::total_cmp)
            .unwrap();
        assert_eq!(plan.cost, exhaustive);

        let chosen: Vec<_> = plan
            .scans
            .iter()
            .map(|scan| {
                scan.alias
                    .strip_prefix('t')
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
            })
            .collect();
        assert!(for_order(&chosen, graph).is_some());
        assert_eq!(estimated_cost(&chosen, keys, graph), plan.cost);
    }
}

#[test]
fn dp_can_beat_greedy_on_the_same_cost_model() {
    let catalog = catalog(&[&[1], &[1], &[1, 2], &[1]]);
    let query = for_order(&[0, 1, 2, 3], &[(0, 1), (1, 2), (2, 3)]).unwrap();
    let (dp, dp_result) = execute_dp(&catalog, &query).unwrap();
    let (greedy, greedy_result) = execute_greedy(&catalog, &query).unwrap();
    assert_eq!(dp.cost, 13.5);
    assert_eq!(greedy.cost, 14.5);
    assert_eq!(
        multiset(dp_result.result.rows),
        multiset(greedy_result.result.rows)
    );
    assert_eq!(execute_dp(&catalog, &query).unwrap().0, dp);
}

#[test]
fn dp_handles_singletons_and_rejects_too_many_aliases() {
    let catalog = catalog(&[&[7]]);
    let mut query = for_order(&[0], &[]).unwrap();
    let (plan, report) = execute_dp(&catalog, &query).unwrap();
    assert_eq!(plan.cost, 1.0);
    assert!(plan.joins.is_empty());
    assert_eq!(report.result.rows, [vec![Value::Int64(7)]]);

    for source in 1..=MAX_DP_TABLES {
        query.joins.push(Join {
            source: Source::new("t0", alias(source)),
            left: column(0),
            right: column(source),
        });
    }
    assert!(matches!(
        execute_dp(&catalog, &query),
        Err(EngineError::DpTableLimit { found, limit })
            if found == MAX_DP_TABLES + 1 && limit == MAX_DP_TABLES
    ));
    query.joins.pop();
    let (plan, report) = execute_dp(&catalog, &query).unwrap();
    assert_eq!(plan.scans.len(), MAX_DP_TABLES);
    assert_eq!(report.result.rows, [vec![Value::Int64(7)]]);
}

#[test]
fn dp_demo_prints_estimates_and_keeps_csv_on_stdout() {
    let output = Command::new(env!("CARGO_BIN_EXE_sql-join-optimizer"))
        .args(["demo", "--planner", "dp"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert_eq!(output.stdout, b"name\nMira\nMira\n");
    let diagnostics = String::from_utf8(output.stderr).unwrap();
    assert!(diagnostics.contains("DP join order: a -> d -> p"));
    assert!(diagnostics.contains("Total estimated cost: 17.50"));
    assert!(diagnostics.contains("Hash join 1: build=1 (right), probe=3, output=2"));
}

fn permutations(sources: &[usize]) -> Vec<Vec<usize>> {
    if sources.is_empty() {
        return vec![Vec::new()];
    }
    let mut orders = Vec::new();
    for &first in sources {
        let remaining: Vec<_> = sources
            .iter()
            .copied()
            .filter(|&item| item != first)
            .collect();
        for suffix in permutations(&remaining) {
            orders.push(std::iter::once(first).chain(suffix).collect());
        }
    }
    orders
}

// Rebuild a public query from the candidate permutation. A source with no
// edge into its prefix would require a Cartesian product.
fn for_order(order: &[usize], graph: &[(usize, usize)]) -> Option<Query> {
    let mut joins = Vec::new();
    for (position, &right) in order.iter().enumerate().skip(1) {
        let left = graph.iter().find_map(|&(a, b)| {
            if a == right && order[..position].contains(&b) {
                Some(b)
            } else if b == right && order[..position].contains(&a) {
                Some(a)
            } else {
                None
            }
        })?;
        joins.push(Join {
            source: Source::new(alias(right), alias(right)),
            left: column(left),
            right: column(right),
        });
    }
    Some(Query {
        from: Source::new(alias(order[0]), alias(order[0])),
        joins,
        filters: Vec::new(),
        projection: (0..order.len()).map(column).collect(),
    })
}

// Independent score for these unfiltered fixtures. Counts and divisors are
// small powers of two or zero, so these comparisons are exact in binary.
fn estimated_cost(order: &[usize], keys: &[&[i64]], graph: &[(usize, usize)]) -> f64 {
    let distinct: Vec<_> = keys
        .iter()
        .map(|keys| keys.iter().collect::<std::collections::HashSet<_>>().len())
        .collect();
    let rows = |prefix: &[usize]| {
        let numerator = prefix
            .iter()
            .map(|&source| keys[source].len())
            .product::<usize>();
        let divisor = graph
            .iter()
            .filter(|(a, b)| prefix.contains(a) && prefix.contains(b))
            .map(|&(a, b)| distinct[a].max(distinct[b]).max(1))
            .product::<usize>();
        numerator as f64 / divisor as f64
    };

    let scans = keys.iter().map(|keys| keys.len()).sum::<usize>() as f64;
    let hash_work: f64 = (1..order.len())
        .map(|position| {
            rows(&order[..position])
                + keys[order[position]].len() as f64
                + rows(&order[..=position])
        })
        .sum();
    scans + hash_work
}

fn catalog(sources: &[&[i64]]) -> Catalog {
    let mut catalog = Catalog::default();
    for (source, keys) in sources.iter().enumerate() {
        let schema = Schema::new(vec![Column::new("id", DataType::Int64)]).unwrap();
        let rows = keys.iter().map(|&key| vec![Value::Int64(key)]).collect();
        catalog
            .insert(alias(source), Table::new(schema, rows).unwrap())
            .unwrap();
    }
    catalog
}

fn alias(source: usize) -> String {
    format!("t{source}")
}

fn column(source: usize) -> ColumnRef {
    ColumnRef::new(alias(source), "id")
}

fn multiset(rows: Vec<Vec<Value>>) -> HashMap<Vec<Value>, usize> {
    let mut counts = HashMap::new();
    for row in rows {
        *counts.entry(row).or_insert(0) += 1;
    }
    counts
}
