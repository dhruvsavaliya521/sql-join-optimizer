use std::fmt;

use crate::data::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub table: String,
    pub alias: String,
}

impl Source {
    pub fn new(table: impl Into<String>, alias: impl Into<String>) -> Self {
        Self {
            table: table.into(),
            alias: alias.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnRef {
    pub alias: String,
    pub name: String,
}

impl ColumnRef {
    pub fn new(alias: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            alias: alias.into(),
            name: name.into(),
        }
    }
}

impl fmt::Display for ColumnRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}", self.alias, self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Join {
    pub source: Source,
    pub left: ColumnRef,
    pub right: ColumnRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub column: ColumnRef,
    pub literal: Value,
}

/// A sequence of inner equijoins followed by conjunctive filters and a projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub from: Source,
    pub joins: Vec<Join>,
    pub filters: Vec<Filter>,
    pub projection: Vec<ColumnRef>,
}
