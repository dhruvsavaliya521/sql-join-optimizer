use std::collections::{HashMap, HashSet, hash_map::Entry};

use crate::error::EngineError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    Int64,
    Text,
}

impl std::fmt::Display for DataType {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Int64 => formatter.write_str("Int64"),
            Self::Text => formatter.write_str("Text"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Int64(i64),
    Text(String),
}

impl Value {
    pub fn data_type(&self) -> DataType {
        match self {
            Self::Int64(_) => DataType::Int64,
            Self::Text(_) => DataType::Text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub data_type: DataType,
}

impl Column {
    pub fn new(name: impl Into<String>, data_type: DataType) -> Self {
        Self {
            name: name.into(),
            data_type,
        }
    }
}

/// An ordered, nonempty list of uniquely named columns.
#[derive(Debug)]
pub struct Schema {
    columns: Vec<Column>,
}

impl Schema {
    pub fn new(columns: Vec<Column>) -> Result<Self, EngineError> {
        let mut names = HashSet::new();
        if columns.is_empty() {
            return Err(EngineError::InvalidSchema("no columns".into()));
        }
        for column in &columns {
            if column.name.is_empty() || !names.insert(&column.name) {
                return Err(EngineError::InvalidSchema(format!(
                    "empty or repeated column name {:?}",
                    column.name
                )));
            }
        }
        Ok(Self { columns })
    }

    pub fn columns(&self) -> &[Column] {
        &self.columns
    }
}

/// Immutable schema and rows. Each cell has the type declared in its column.
#[derive(Debug)]
pub struct Table {
    schema: Schema,
    rows: Vec<Vec<Value>>,
}

impl Table {
    pub fn new(schema: Schema, rows: Vec<Vec<Value>>) -> Result<Self, EngineError> {
        for (index, row) in rows.iter().enumerate() {
            if row.len() != schema.columns.len() {
                return Err(EngineError::RowWidth {
                    row: index + 1,
                    expected: schema.columns.len(),
                    found: row.len(),
                });
            }
            for (value, column) in row.iter().zip(schema.columns()) {
                if value.data_type() != column.data_type {
                    return Err(EngineError::RowType {
                        row: index + 1,
                        column: column.name.clone(),
                        expected: column.data_type,
                        found: value.data_type(),
                    });
                }
            }
        }
        Ok(Self { schema, rows })
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn rows(&self) -> &[Vec<Value>] {
        &self.rows
    }
}

#[derive(Debug, Default)]
pub struct Catalog {
    tables: HashMap<String, Table>,
}

impl Catalog {
    pub fn insert(&mut self, name: impl Into<String>, table: Table) -> Result<(), EngineError> {
        match self.tables.entry(name.into()) {
            Entry::Vacant(entry) => {
                entry.insert(table);
                Ok(())
            }
            Entry::Occupied(entry) => Err(EngineError::DuplicateTable(entry.key().clone())),
        }
    }

    pub fn table(&self, name: &str) -> Result<&Table, EngineError> {
        self.tables
            .get(name)
            .ok_or_else(|| EngineError::UnknownTable(name.into()))
    }
}
