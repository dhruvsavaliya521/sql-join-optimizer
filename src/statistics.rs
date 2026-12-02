use std::collections::{HashMap, HashSet};

use crate::{
    data::Value,
    plan::{BoundQuery, BoundSource},
};

pub(crate) struct TableStats {
    pub base_rows: usize,
    pub filtered_rows: f64,
    distinct: HashMap<usize, usize>,
    constrained: HashSet<usize>,
}

impl TableStats {
    pub fn join_distinct(&self, column: usize, input_rows: f64) -> f64 {
        if self.constrained.contains(&column) {
            1.0
        } else {
            (self.distinct[&column] as f64)
                .min(self.filtered_rows)
                .min(input_rows)
                .max(1.0)
        }
    }
}

pub(crate) fn collect(query: &BoundQuery<'_>) -> Vec<TableStats> {
    let mut columns = vec![Vec::new(); query.sources.len()];
    for column in query.edges.iter().flatten() {
        columns[column.source].push(column.index);
    }
    query
        .sources
        .iter()
        .zip(columns)
        .map(|(source, join_columns)| table_stats(source, join_columns))
        .collect()
}

fn table_stats(source: &BoundSource<'_>, mut columns: Vec<usize>) -> TableStats {
    columns.extend(source.filters.iter().map(|&(index, _)| index));
    columns.sort_unstable();
    columns.dedup();
    let mut values: Vec<HashSet<&Value>> = vec![HashSet::new(); columns.len()];
    for row in source.table.rows() {
        for (&index, values) in columns.iter().zip(&mut values) {
            values.insert(&row[index]);
        }
    }
    let distinct: HashMap<_, _> = columns
        .into_iter()
        .zip(values.iter().map(HashSet::len))
        .collect();

    let base_rows = source.table.rows().len();
    let mut filtered_rows = base_rows as f64;
    let mut literals = HashMap::new();
    for &(index, literal) in &source.filters {
        match literals.insert(index, literal) {
            None => filtered_rows /= distinct[&index].max(1) as f64,
            Some(previous) if previous != literal => filtered_rows = 0.0,
            Some(_) => {}
        }
    }

    TableStats {
        base_rows,
        filtered_rows,
        distinct,
        constrained: literals.into_keys().collect(),
    }
}
