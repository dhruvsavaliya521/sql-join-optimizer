use std::{collections::HashMap, path::Path, process::Command};

use sql_join_optimizer::{
    BuildSide, HashJoinStats, JoinAlgorithm,
    data::{Catalog, Column, DataType, Schema, Table, Value},
    demo,
    error::EngineError,
    execute, execute_with_algorithm,
    query::{ColumnRef, Filter, Join, Query, Source},
};

#[test]
fn on_disk_fixture_returns_two_mira_rows() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo");
    let result = demo::run(&fixture).unwrap();
    assert_eq!(result.columns, ["name"]);
    assert_eq!(
        multiset(result.rows),
        HashMap::from([(vec![text("Mira")], 2)])
    );
}

#[test]
fn demo_subcommand_prints_csv() {
    let result = Command::new(env!("CARGO_BIN_EXE_sql-join-optimizer"))
        .arg("demo")
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    assert_eq!(result.stdout, b"name\nMira\nMira\n");
    assert!(result.stderr.is_empty());
}

#[test]
fn hash_demo_prints_results_and_reports_each_join_separately() {
    let output = Command::new(env!("CARGO_BIN_EXE_sql-join-optimizer"))
        .args(["demo", "--join", "hash"])
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert_eq!(output.stdout, b"name\nMira\nMira\n");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        concat!(
            "Hash join 1: build=2 (right), probe=3, output=3\n",
            "Hash join 2: build=2 (right), probe=3, output=3\n",
        )
    );
}

#[test]
fn duplicate_keys_emit_every_matching_pair() {
    let catalog = pair_catalog(
        &[(1, "first"), (1, "second")],
        &[(1, "a"), (1, "b"), (1, "c")],
    );
    let mut query = pair_query();
    // Operand spelling can be reversed. Output still follows the projection.
    let join = &mut query.joins[0];
    std::mem::swap(&mut join.left, &mut join.right);
    let result = execute(&catalog, &query).unwrap();
    let expected = ["first", "second"].into_iter().flat_map(|left| {
        ["a", "b", "c"]
            .into_iter()
            .map(move |right| vec![text(left), text(right)])
    });
    assert_eq!(result.columns, ["label", "label"]);
    let expected = multiset(expected);
    assert_eq!(multiset(result.rows), expected);

    let hash = execute_with_algorithm(&catalog, &query, JoinAlgorithm::Hash).unwrap();
    assert_eq!(hash.result.columns, ["label", "label"]);
    assert_eq!(multiset(hash.result.rows), expected);
    assert_eq!(
        hash.hash_joins,
        [HashJoinStats {
            build_side: BuildSide::Left,
            build_rows: 2,
            probe_rows: 3,
            output_rows: 6,
        }]
    );
}

#[test]
fn hash_join_matches_reference_on_seeded_small_inputs() {
    let mut seed = 42_u64;
    let mut rows = |count| {
        (0..count)
            .map(|position| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let key = ((seed >> 32) % 5) as i64 - 2;
                let label = ["a", "b", "c"][position % 3];
                (key, label)
            })
            .collect::<Vec<_>>()
    };

    let query = pair_query();
    for left_count in 0..8 {
        for right_count in 0..8 {
            let catalog = pair_catalog(&rows(left_count), &rows(right_count));
            let reference = execute(&catalog, &query).unwrap();
            let hash = execute_with_algorithm(&catalog, &query, JoinAlgorithm::Hash).unwrap();
            assert_eq!(hash.result.columns, reference.columns);
            assert_eq!(
                hash.hash_joins,
                [HashJoinStats {
                    build_side: if left_count < right_count {
                        BuildSide::Left
                    } else {
                        BuildSide::Right
                    },
                    build_rows: left_count.min(right_count),
                    probe_rows: left_count.max(right_count),
                    output_rows: reference.rows.len(),
                }]
            );
            assert_eq!(
                multiset(hash.result.rows),
                multiset(reference.rows),
                "left_count={left_count}, right_count={right_count}"
            );
        }
    }
}

#[test]
fn empty_input_on_either_side_keeps_projected_schema() {
    for catalog in [
        pair_catalog(&[], &[(1, "present")]),
        pair_catalog(&[(1, "present")], &[]),
    ] {
        let result = execute(&catalog, &pair_query()).unwrap();
        assert_eq!(result.columns, ["label", "label"]);
        assert!(result.rows.is_empty());
    }
}

#[test]
fn unmatched_keys_are_excluded() {
    let catalog = pair_catalog(&[(-1, "miss"), (0, "left")], &[(0, "right"), (1, "miss")]);
    let result = execute(&catalog, &pair_query()).unwrap();
    assert_eq!(
        multiset(result.rows),
        multiset([vec![text("left"), text("right")]])
    );
}

#[test]
fn self_join_resolves_aliases_and_combines_typed_filters() {
    let catalog = pair_catalog(&[(1, "keep"), (1, "drop"), (2, "keep")], &[]);
    let mut query = pair_query();
    query.joins[0].source.table = "left".into();
    query.filters = vec![
        Filter {
            column: ColumnRef::new("a", "id"),
            literal: Value::Int64(1),
        },
        Filter {
            column: ColumnRef::new("b", "label"),
            literal: text("drop"),
        },
    ];
    query.projection.swap(0, 1);
    let result = execute(&catalog, &query).unwrap();
    assert_eq!(
        multiset(result.rows),
        multiset([
            vec![text("drop"), text("keep")],
            vec![text("drop"), text("drop")]
        ])
    );
}

#[test]
fn single_table_query_can_scan_filter_and_project() {
    let catalog = pair_catalog(&[(1, "drop"), (2, "keep")], &[]);
    let mut query = pair_query();
    query.joins.clear();
    query.filters = vec![Filter {
        column: ColumnRef::new("a", "label"),
        literal: text("keep"),
    }];
    query.projection = vec![ColumnRef::new("a", "id")];
    let result = execute(&catalog, &query).unwrap();
    assert_eq!(result.columns, ["id"]);
    assert_eq!(multiset(result.rows), multiset([vec![Value::Int64(2)]]));
}

#[test]
fn invalid_references_and_types_fail_even_with_empty_tables() {
    let catalog = pair_catalog(&[], &[]);
    let mut query = pair_query();
    query.projection[0] = ColumnRef::new("a", "missing");
    assert!(matches!(
        execute(&catalog, &query),
        Err(EngineError::UnknownColumn(column)) if column == query.projection[0]
    ));

    let mut query = pair_query();
    query.joins[0].source.alias = "a".into();
    assert!(matches!(
        execute(&catalog, &query),
        Err(EngineError::DuplicateAlias(alias)) if alias == "a"
    ));

    let mut query = pair_query();
    query.from.table = "missing".into();
    assert!(matches!(
        execute(&catalog, &query),
        Err(EngineError::UnknownTable(table)) if table == "missing"
    ));

    let mut query = pair_query();
    query.joins[0].right = ColumnRef::new("a", "id");
    assert!(matches!(
        execute(&catalog, &query),
        Err(EngineError::InvalidJoin(_))
    ));

    let mut query = pair_query();
    query.joins[0].right = ColumnRef::new("b", "label");
    assert!(matches!(
        execute(&catalog, &query),
        Err(EngineError::TypeMismatch {
            expected: DataType::Int64,
            found: DataType::Text,
            ..
        })
    ));

    let mut query = pair_query();
    query.filters.push(Filter {
        column: ColumnRef::new("a", "id"),
        literal: text("1"),
    });
    assert!(matches!(
        execute(&catalog, &query),
        Err(EngineError::TypeMismatch {
            expected: DataType::Text,
            found: DataType::Int64,
            ..
        })
    ));
}

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn multiset(rows: impl IntoIterator<Item = Vec<Value>>) -> HashMap<Vec<Value>, usize> {
    let mut counts = HashMap::new();
    for row in rows {
        *counts.entry(row).or_insert(0) += 1;
    }
    counts
}

fn pair_catalog(left: &[(i64, &str)], right: &[(i64, &str)]) -> Catalog {
    let mut catalog = Catalog::default();
    for (name, data) in [("left", left), ("right", right)] {
        let schema = Schema::new(vec![
            Column::new("id", DataType::Int64),
            Column::new("label", DataType::Text),
        ])
        .unwrap();
        let rows = data
            .iter()
            .map(|&(id, label)| vec![Value::Int64(id), text(label)])
            .collect();
        catalog
            .insert(name, Table::new(schema, rows).unwrap())
            .unwrap();
    }
    catalog
}

fn pair_query() -> Query {
    Query {
        from: Source::new("left", "a"),
        joins: vec![Join {
            source: Source::new("right", "b"),
            left: ColumnRef::new("a", "id"),
            right: ColumnRef::new("b", "id"),
        }],
        filters: vec![],
        projection: vec![ColumnRef::new("a", "label"), ColumnRef::new("b", "label")],
    }
}

#[test]
fn greedy_pushes_doctor_filter_before_joining_and_prints_estimates() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo");
    let catalog = demo::load_catalog(&fixture).unwrap();
    let mut query = demo::query();
    let reference = execute(&catalog, &query).unwrap();
    let (plan, report) = sql_join_optimizer::execute_greedy(&catalog, &query).unwrap();
    let aliases: Vec<_> = plan.scans.iter().map(|scan| scan.alias.as_str()).collect();
    assert_eq!(aliases, ["a", "d", "p"]);
    assert_eq!(plan.scans[1].input_rows, 2);
    assert_eq!(plan.scans[1].estimated_rows, 1.0);
    assert_eq!(plan.joins[0].cost, 10.5);
    assert_eq!(plan.cost, 17.5);
    assert_eq!(report.hash_joins[0].build_rows, 1);
    assert_eq!(report.hash_joins[0].output_rows, 2);
    assert_eq!(report.result.columns, reference.columns);
    assert_eq!(multiset(report.result.rows), multiset(reference.rows));

    let output = Command::new(env!("CARGO_BIN_EXE_sql-join-optimizer"))
        .args(["demo", "--planner", "greedy"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    assert_eq!(output.stdout, b"name\nMira\nMira\n");
    let diagnostics = String::from_utf8(output.stderr).unwrap();
    assert!(diagnostics.contains("Greedy join order: a -> d -> p"));
    assert!(diagnostics.contains("Join d: estimated output=1.50, cumulative cost=10.50"));

    query.filters.clear();
    let (plan, _) = sql_join_optimizer::execute_greedy(&catalog, &query).unwrap();
    let aliases: Vec<_> = plan.scans.iter().map(|scan| scan.alias.as_str()).collect();
    assert_eq!(aliases, ["a", "p", "d"]);
}

#[test]
fn greedy_can_start_at_a_later_pair_and_attach_the_original_from() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/demo");
    let catalog = demo::load_catalog(&fixture).unwrap();
    let mut query = demo::query();
    let original_from = query.from;
    query.from = std::mem::replace(&mut query.joins[0].source, original_from);
    query.projection.push(ColumnRef::new("a", "id"));
    query.projection.push(ColumnRef::new("d", "specialty"));

    let reference = execute(&catalog, &query).unwrap();
    let (plan, report) = sql_join_optimizer::execute_greedy(&catalog, &query).unwrap();
    let aliases: Vec<_> = plan.scans.iter().map(|scan| scan.alias.as_str()).collect();
    assert_eq!(aliases, ["a", "d", "p"]);
    assert_eq!(report.result.columns, reference.columns);
    assert_eq!(multiset(report.result.rows), multiset(reference.rows));
}

#[test]
fn greedy_handles_ties_empty_inputs_and_repeated_filters() {
    let catalog = pair_catalog(&[], &[(1, "present"), (2, "other")]);
    let mut query = pair_query();
    let filter = Filter {
        column: ColumnRef::new("b", "id"),
        literal: Value::Int64(1),
    };
    query.filters = vec![filter.clone(), filter];
    let (plan, report) = sql_join_optimizer::execute_greedy(&catalog, &query).unwrap();
    assert_eq!(plan.scans[0].alias, "a");
    assert_eq!(plan.scans[1].estimated_rows, 1.0);
    assert_eq!(plan.joins[0].estimated_rows, 0.0);
    assert_eq!(plan.cost, 3.0);
    assert!(report.result.rows.is_empty());

    query.filters[1].literal = Value::Int64(2);
    let (plan, _) = sql_join_optimizer::execute_greedy(&catalog, &query).unwrap();
    assert_eq!(plan.scans[1].estimated_rows, 0.0);

    query.joins.clear();
    query.filters.clear();
    query.projection.pop();
    let (plan, report) = sql_join_optimizer::execute_greedy(&catalog, &query).unwrap();
    assert_eq!(plan.cost, 0.0);
    assert!(plan.joins.is_empty());
    assert!(report.hash_joins.is_empty());
}
