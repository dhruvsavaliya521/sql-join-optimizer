use std::time::{Duration, Instant};

use crate::{HashJoinStats, JoinAlgorithm, data::Value, hash_join, plan::Plan};

#[derive(Debug)]
pub struct OperatorActual {
    pub rows: usize,
    /// Inclusive elapsed time, including child execution.
    pub elapsed: Duration,
    pub hash_join: Option<HashJoinStats>,
}

#[derive(Default)]
pub(crate) struct Executor {
    pub hash_joins: Vec<HashJoinStats>,
    pub profile: Option<Vec<OperatorActual>>,
}

impl Executor {
    pub fn execute(&mut self, plan: &Plan<'_>) -> Vec<Vec<Value>> {
        let started = self.profile.is_some().then(Instant::now);
        let mut hash = None;
        let rows = match plan {
            Plan::Scan { table, .. } => table.rows().to_vec(),
            Plan::Join {
                left,
                right,
                left_key,
                right_key,
                algorithm,
            } => {
                let left = self.execute(left);
                let right = self.execute(right);
                match algorithm {
                    JoinAlgorithm::NestedLoop => nested_loop(&left, &right, *left_key, *right_key),
                    JoinAlgorithm::Hash => {
                        let (rows, stats) = hash_join::join(&left, &right, *left_key, *right_key);
                        self.hash_joins.push(stats);
                        hash = Some(stats);
                        rows
                    }
                }
            }
            Plan::Filter { input, predicates } => {
                let mut rows = self.execute(input);
                rows.retain(|row| {
                    predicates
                        .iter()
                        .all(|(index, value)| &row[*index] == *value)
                });
                rows
            }
            Plan::Project { input, columns } => self
                .execute(input)
                .into_iter()
                .map(|row| columns.iter().map(|&index| row[index].clone()).collect())
                .collect(),
        };
        if let Some((profile, started)) = self.profile.as_mut().zip(started) {
            profile.push(OperatorActual {
                rows: rows.len(),
                elapsed: started.elapsed(),
                hash_join: hash,
            });
        }
        rows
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
