use std::collections::{HashMap, HashSet};

use crate::{
    JoinAlgorithm,
    data::{Catalog, DataType, Table, Value},
    error::EngineError,
    query::{ColumnRef, Query, Source},
};

/// A bound plan. Column positions are relative to the operator's inputs.
pub(crate) enum Plan<'a> {
    Scan(&'a Table),
    Join {
        left: Box<Plan<'a>>,
        right: Box<Plan<'a>>,
        left_key: usize,
        right_key: usize,
        algorithm: JoinAlgorithm,
    },
    Filter {
        input: Box<Plan<'a>>,
        predicates: Vec<(usize, &'a Value)>,
    },
    Project {
        input: Box<Plan<'a>>,
        columns: Vec<usize>,
    },
}

pub(crate) fn bind<'a>(
    catalog: &'a Catalog,
    query: &'a Query,
    algorithm: JoinAlgorithm,
) -> Result<Plan<'a>, EngineError> {
    if query.projection.is_empty() {
        return Err(EngineError::EmptyProjection);
    }
    let mut binding = Binding {
        catalog,
        aliases: HashSet::new(),
        columns: HashMap::new(),
    };
    let mut plan = binding.scan(&query.from)?;
    for join in &query.joins {
        let right_offset = binding.columns.len();
        let right = binding.scan(&join.source)?;
        let lhs = binding.column(&join.left, Some(DataType::Int64))?;
        let rhs = binding.column(&join.right, Some(DataType::Int64))?;
        let (left_key, right_key) = match (lhs < right_offset, rhs < right_offset) {
            (true, false) => (lhs, rhs - right_offset),
            (false, true) => (rhs, lhs - right_offset),
            _ => return Err(EngineError::InvalidJoin(join.source.alias.clone())),
        };
        plan = Plan::Join {
            left: Box::new(plan),
            right: Box::new(right),
            left_key,
            right_key,
            algorithm,
        };
    }
    if !query.filters.is_empty() {
        let predicates = query
            .filters
            .iter()
            .map(|filter| {
                let index = binding.column(&filter.column, Some(filter.literal.data_type()))?;
                Ok((index, &filter.literal))
            })
            .collect::<Result<_, EngineError>>()?;
        plan = Plan::Filter {
            input: Box::new(plan),
            predicates,
        };
    }
    let columns = query
        .projection
        .iter()
        .map(|column| binding.column(column, None))
        .collect::<Result<_, _>>()?;
    Ok(Plan::Project {
        input: Box::new(plan),
        columns,
    })
}

struct Binding<'a> {
    catalog: &'a Catalog,
    aliases: HashSet<&'a str>,
    columns: HashMap<ColumnRef, (usize, DataType)>,
}

impl<'a> Binding<'a> {
    fn scan(&mut self, source: &'a Source) -> Result<Plan<'a>, EngineError> {
        if source.alias.is_empty() {
            return Err(EngineError::InvalidAlias);
        }
        if !self.aliases.insert(&source.alias) {
            return Err(EngineError::DuplicateAlias(source.alias.clone()));
        }
        let table = self.catalog.table(&source.table)?;
        let offset = self.columns.len();
        for (index, column) in table.schema().columns().iter().enumerate() {
            self.columns.insert(
                ColumnRef::new(&source.alias, &column.name),
                (offset + index, column.data_type),
            );
        }
        Ok(Plan::Scan(table))
    }

    fn column(&self, column: &ColumnRef, expected: Option<DataType>) -> Result<usize, EngineError> {
        let &(index, found) = self
            .columns
            .get(column)
            .ok_or_else(|| EngineError::UnknownColumn(column.clone()))?;
        if let Some(expected) = expected
            && expected != found
        {
            return Err(EngineError::TypeMismatch {
                column: column.clone(),
                expected,
                found,
            });
        }
        Ok(index)
    }
}
