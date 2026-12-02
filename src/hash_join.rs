use std::collections::HashMap;

use crate::{BuildSide, HashJoinStats, data::Value};

pub(crate) fn join(
    left_rows: &[Vec<Value>],
    right_rows: &[Vec<Value>],
    left_key: usize,
    right_key: usize,
) -> (Vec<Vec<Value>>, HashJoinStats) {
    let (build, probe, build_key, probe_key, build_side) = if left_rows.len() < right_rows.len() {
        (left_rows, right_rows, left_key, right_key, BuildSide::Left)
    } else {
        (right_rows, left_rows, right_key, left_key, BuildSide::Right)
    };

    let mut index: HashMap<i64, Vec<usize>> = HashMap::new();
    for (position, row) in build.iter().enumerate() {
        let key = integer_key(row, build_key);
        index.entry(key).or_default().push(position);
    }

    let mut output = Vec::new();
    for row in probe {
        let key = integer_key(row, probe_key);
        if let Some(positions) = index.get(&key) {
            for &position in positions {
                let (left, right) = match build_side {
                    BuildSide::Left => (&build[position], row),
                    BuildSide::Right => (row, &build[position]),
                };
                output.push(left.iter().chain(right).cloned().collect());
            }
        }
    }

    let stats = HashJoinStats {
        build_side,
        build_rows: build.len(),
        probe_rows: probe.len(),
        output_rows: output.len(),
    };
    (output, stats)
}

fn integer_key(row: &[Value], position: usize) -> i64 {
    let Value::Int64(key) = row[position] else {
        unreachable!("the binder requires Int64 join keys");
    };
    key
}
