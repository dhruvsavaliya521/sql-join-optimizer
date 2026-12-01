use crate::{data::Value, plan::Plan};

pub(crate) fn execute(plan: &Plan<'_>) -> Vec<Vec<Value>> {
    match plan {
        Plan::Scan(table) => table.rows().to_vec(),
        Plan::NestedLoop {
            left,
            right,
            left_key,
            right_key,
        } => {
            let left_rows = execute(left);
            let right_rows = execute(right);
            nested_loop(&left_rows, &right_rows, *left_key, *right_key)
        }
        Plan::Filter { input, predicates } => {
            let mut rows = execute(input);
            rows.retain(|row| {
                predicates
                    .iter()
                    .all(|(index, value)| &row[*index] == *value)
            });
            rows
        }
        Plan::Project { input, columns } => execute(input)
            .into_iter()
            .map(|row| columns.iter().map(|&index| row[index].clone()).collect())
            .collect(),
    }
}

fn nested_loop(
    left_rows: &[Vec<Value>],
    right_rows: &[Vec<Value>],
    left_key: usize,
    right_key: usize,
) -> Vec<Vec<Value>> {
    let mut output = Vec::new();
    for left in left_rows {
        for right in right_rows {
            if left[left_key] == right[right_key] {
                let row = left.iter().chain(right).cloned().collect();
                output.push(row);
            }
        }
    }
    output
}
