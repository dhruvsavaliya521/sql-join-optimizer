use std::{
    path::{Path, PathBuf},
    process::Command,
};

use sql_join_optimizer::{
    catalog_file::load_catalog,
    data::Value,
    diagnostics::{self, Planner},
    sql::{self, StatementMode},
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/demo")
        .join(name)
}

#[test]
fn sql_resolves_names_literals_and_explain_prefix() {
    let catalog = load_catalog(fixture("catalog.tsv")).unwrap();
    let statement = sql::parse(
        &catalog,
        "-- example\nEXPLAIN ANALYZE SeLeCt name FROM patients p WHERE +10 = p.id AND name = 'Léa''s';",
    ).unwrap();
    assert_eq!(statement.mode, StatementMode::Analyze);
    assert_eq!(statement.query.projection[0].alias, "p");
    assert_eq!(statement.query.filters[0].literal, Value::Int64(10));
    assert_eq!(
        statement.query.filters[1].literal,
        Value::Text("Léa's".into())
    );
    let plan = diagnostics::prepare(&catalog, &statement.query, Planner::Dp).unwrap();
    assert!(plan.analyze().result.rows.is_empty());
}

#[test]
fn rejects_ambiguous_columns_and_unsupported_sql_before_execution() {
    let catalog = load_catalog(fixture("catalog.tsv")).unwrap();
    for (query, message) in [
        (
            "SELECT id FROM patients p JOIN doctors d ON p.id = d.id",
            "ambiguous column id",
        ),
        (
            "SELECT p.name FROM patients p, doctors d",
            "unexpected clause",
        ),
        (
            "SELECT p.name FROM patients p LEFT JOIN doctors d ON p.id = d.id",
            "unexpected clause",
        ),
        (
            "SELECT name FROM patients WHERE name = NULL",
            "NULL is unsupported",
        ),
        (
            "SELECT name FROM patients WHERE id > 1",
            "unsupported character or operator",
        ),
        (
            "SELECT name FROM patients WHERE id = 9223372036854775808",
            "signed 64-bit integer",
        ),
        (
            "SELECT name FROM patients; SELECT id FROM doctors",
            "extra statement",
        ),
        (
            "SELECT name FROM patients WHERE name = 'unterminated",
            "unterminated string literal",
        ),
    ] {
        assert!(
            sql::parse(&catalog, query)
                .unwrap_err()
                .to_string()
                .contains(message),
            "{query}"
        );
    }

    for (query, message) in [
        (
            "SELECT p.name FROM patients p JOIN doctors d ON p.id = p.id",
            "must connect",
        ),
        (
            "SELECT p.name FROM patients p WHERE p.id = '10'",
            "expected Text, found Int64",
        ),
        (
            "SELECT p.name FROM patients p JOIN doctors d ON p.name = d.specialty",
            "expected Int64",
        ),
    ] {
        let statement = sql::parse(&catalog, query).unwrap();
        let Err(error) = diagnostics::prepare(&catalog, &statement.query, Planner::Greedy) else {
            panic!("expected binding to reject {query}");
        };
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn analyzed_plan_matches_estimates_to_operators_for_each_planner() {
    let catalog = load_catalog(fixture("catalog.tsv")).unwrap();
    let statement = sql::parse(
        &catalog,
        &std::fs::read_to_string(fixture("query.sql")).unwrap(),
    )
    .unwrap();
    for planner in [Planner::Written, Planner::Greedy, Planner::Dp] {
        let plan = diagnostics::prepare(&catalog, &statement.query, planner).unwrap();
        let analysis = plan.analyze();
        assert_eq!(plan.run(), analysis.result);
        assert_eq!(analysis.result.rows.len(), 2);
        assert_eq!(plan.operators.len(), 7);
        assert_eq!(plan.operators.len(), analysis.operators.len());
        for (operator, actual) in plan.operators.iter().zip(analysis.operators.iter()) {
            assert!(actual.elapsed <= analysis.execution_time);
            if operator.name.starts_with("Hash Join") {
                assert_eq!(actual.hash_join.unwrap().output_rows, actual.rows);
            } else {
                assert!(actual.hash_join.is_none());
            }
            if operator.name.starts_with("Filter d") {
                assert_eq!(operator.rows, 1.0);
                assert_eq!(actual.rows, 1);
            }
        }
        assert_eq!(plan.operators.last().unwrap().name, "Project");
    }
}

#[test]
fn sql_commands_keep_results_and_diagnostics_distinct() {
    let run = |command, planner| {
        let output = Command::new(env!("CARGO_BIN_EXE_sql-join-optimizer"))
            .arg(command)
            .arg("--catalog")
            .arg(fixture("catalog.tsv"))
            .arg("--query")
            .arg(fixture("query.sql"))
            .args(["--planner", planner])
            .current_dir(std::env::temp_dir())
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        assert!(output.stderr.is_empty());
        String::from_utf8(output.stdout).unwrap()
    };

    assert_eq!(run("run", "written"), "name\nMira\nMira\n");
    let estimates = run("explain", "greedy");
    assert!(estimates.contains("estimated rows=1.50"));
    assert!(estimates.contains("Planning time:"));
    assert!(!estimates.contains("Execution time:"));
    assert!(!estimates.contains("actual rows="));
    let measured = run("analyze", "dp");
    assert!(measured.contains("Execution time:"));
    assert!(measured.contains("Hash Join (add d)  estimated rows=1.50, actual rows=2"));
    assert!(measured.contains("build=1 (right), probe=3"));
}

#[test]
fn forced_orders_use_the_shared_cost_model_and_require_connected_prefixes() {
    let catalog = load_catalog(fixture("catalog.tsv")).unwrap();
    let statement = sql::parse(
        &catalog,
        &std::fs::read_to_string(fixture("query.sql")).unwrap(),
    )
    .unwrap();
    let query = &statement.query;
    let dp = diagnostics::prepare(&catalog, query, Planner::Dp).unwrap();
    let forward = diagnostics::prepare_in_order(&catalog, query, &["a", "d", "p"]).unwrap();
    let reversed = diagnostics::prepare_in_order(&catalog, query, &["d", "a", "p"]).unwrap();
    assert_eq!(forward.estimates, dp.estimates);
    assert_eq!(reversed.estimates.cost, dp.estimates.cost);
    assert_eq!(reversed.run(), dp.run());

    for order in [
        &["a", "p"][..],
        &["a", "p", "p"],
        &["a", "p", "unknown"],
        &["p", "d", "a"],
    ] {
        assert!(matches!(
            diagnostics::prepare_in_order(&catalog, query, order),
            Err(sql_join_optimizer::error::EngineError::InvalidOrder(_))
        ));
    }
}
