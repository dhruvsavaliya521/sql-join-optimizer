use std::collections::HashMap;

use crate::{
    JoinAlgorithm,
    data::{Catalog, DataType, Table, Value},
    error::EngineError,
    query::{ColumnRef, Query, Source},
};

/// A bound plan. Column positions are relative to the operator's inputs.
pub(crate) enum Plan<'a> {
    Scan {
        table: &'a Table,
        alias: &'a str,
    },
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

/// Position in a base table, independent of where the table appears in a plan.
#[derive(Clone, Copy)]
pub(crate) struct BoundColumn {
    pub source: usize,
    pub index: usize,
}

pub(crate) struct BoundSource<'a> {
    pub alias: &'a str,
    pub table: &'a Table,
    pub filters: Vec<(usize, &'a Value)>,
}

pub(crate) struct BoundQuery<'a> {
    pub sources: Vec<BoundSource<'a>>,
    /// Each edge connects a preceding source to the source introduced by that JOIN.
    pub edges: Vec<[BoundColumn; 2]>,
    projection: Vec<BoundColumn>,
    filters: Vec<(BoundColumn, &'a Value)>,
}

pub(crate) fn bind<'a>(
    catalog: &'a Catalog,
    query: &'a Query,
) -> Result<BoundQuery<'a>, EngineError> {
    if query.projection.is_empty() {
        return Err(EngineError::EmptyProjection);
    }
    let mut binding = Binding {
        catalog,
        sources: Vec::new(),
        aliases: HashMap::new(),
    };
    binding.add_source(&query.from)?;
    let mut edges = Vec::new();
    for join in &query.joins {
        let added = binding.add_source(&join.source)?;
        let lhs = binding.column(&join.left, Some(DataType::Int64))?;
        let rhs = binding.column(&join.right, Some(DataType::Int64))?;
        let edge = match (lhs.source == added, rhs.source == added) {
            (false, true) => [lhs, rhs],
            (true, false) => [rhs, lhs],
            _ => return Err(EngineError::InvalidJoin(join.source.alias.clone())),
        };
        edges.push(edge);
    }

    let mut filters = Vec::new();
    for filter in &query.filters {
        let column = binding.column(&filter.column, Some(filter.literal.data_type()))?;
        filters.push((column, &filter.literal));
        binding.sources[column.source]
            .filters
            .push((column.index, &filter.literal));
    }
    let projection = query
        .projection
        .iter()
        .map(|column| binding.column(column, None))
        .collect::<Result<_, _>>()?;
    Ok(BoundQuery {
        sources: binding.sources,
        edges,
        projection,
        filters,
    })
}

impl<'a> BoundQuery<'a> {
    pub(crate) fn physical_plan(
        &self,
        first: usize,
        edges: &[[BoundColumn; 2]],
        algorithm: JoinAlgorithm,
        push_filters: bool,
    ) -> Plan<'a> {
        let mut offsets = vec![0; self.sources.len()];
        let mut width = self.sources[first].table.schema().columns().len();
        let mut plan = self.scan(first, push_filters);
        for &[left, right] in edges {
            plan = Plan::Join {
                left: Box::new(plan),
                right: Box::new(self.scan(right.source, push_filters)),
                left_key: offsets[left.source] + left.index,
                right_key: right.index,
                algorithm,
            };
            offsets[right.source] = width;
            width += self.sources[right.source].table.schema().columns().len();
        }
        let position = |column: BoundColumn| offsets[column.source] + column.index;
        if !push_filters && !self.filters.is_empty() {
            plan = Plan::Filter {
                input: Box::new(plan),
                predicates: self
                    .filters
                    .iter()
                    .map(|&(column, literal)| (position(column), literal))
                    .collect(),
            };
        }
        Plan::Project {
            input: Box::new(plan),
            columns: self.projection.iter().copied().map(position).collect(),
        }
    }

    fn scan(&self, source: usize, push_filters: bool) -> Plan<'a> {
        let source = &self.sources[source];
        let scan = Plan::Scan {
            table: source.table,
            alias: source.alias,
        };
        if push_filters && !source.filters.is_empty() {
            Plan::Filter {
                input: Box::new(scan),
                predicates: source.filters.clone(),
            }
        } else {
            scan
        }
    }
}

struct Binding<'a> {
    catalog: &'a Catalog,
    sources: Vec<BoundSource<'a>>,
    aliases: HashMap<&'a str, usize>,
}

impl<'a> Binding<'a> {
    fn add_source(&mut self, source: &'a Source) -> Result<usize, EngineError> {
        if source.alias.is_empty() {
            return Err(EngineError::InvalidAlias);
        }
        if self.aliases.contains_key(source.alias.as_str()) {
            return Err(EngineError::DuplicateAlias(source.alias.clone()));
        }
        let table = self.catalog.table(&source.table)?;
        let index = self.sources.len();
        self.aliases.insert(&source.alias, index);
        self.sources.push(BoundSource {
            alias: &source.alias,
            table,
            filters: Vec::new(),
        });
        Ok(index)
    }

    fn column(
        &self,
        column: &ColumnRef,
        expected: Option<DataType>,
    ) -> Result<BoundColumn, EngineError> {
        let unknown = || EngineError::UnknownColumn(column.clone());
        let &source = self
            .aliases
            .get(column.alias.as_str())
            .ok_or_else(unknown)?;
        let (index, definition) = self.sources[source]
            .table
            .schema()
            .columns()
            .iter()
            .enumerate()
            .find(|(_, definition)| definition.name == column.name)
            .ok_or_else(unknown)?;
        if let Some(expected) = expected
            && expected != definition.data_type
        {
            return Err(EngineError::TypeMismatch {
                column: column.clone(),
                expected,
                found: definition.data_type,
            });
        }
        Ok(BoundColumn { source, index })
    }
}

pub(crate) fn extension(
    [a, b]: [BoundColumn; 2],
    contains: impl Fn(usize) -> bool,
) -> Option<[BoundColumn; 2]> {
    match (contains(a.source), contains(b.source)) {
        (true, false) => Some([a, b]),
        (false, true) => Some([b, a]),
        _ => None,
    }
}
