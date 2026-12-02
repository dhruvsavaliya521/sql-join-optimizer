use std::{fs, path::Path};

use crate::{
    data::{Catalog, Column, DataType, Schema},
    error::EngineError,
    load_csv,
};

/// Load a tab-separated catalog of typed CSV tables.
pub fn load_catalog(path: impl AsRef<Path>) -> Result<Catalog, EngineError> {
    let path = path.as_ref();
    let text = fs::read_to_string(path).map_err(|source| EngineError::Io {
        path: path.into(),
        source,
    })?;
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let mut catalog = Catalog::default();
    for (line, record) in text.lines().enumerate() {
        if record.trim().is_empty() || record.trim_start().starts_with('#') {
            continue;
        }
        let problem = |reason: String| EngineError::Catalog {
            path: path.into(),
            line: line + 1,
            reason,
        };
        let mut fields = record.split('\t');
        let table = fields.next().unwrap();
        let Some(file) = fields.next().filter(|file| !file.is_empty()) else {
            return Err(problem(
                "expected a table, CSV path, and typed columns separated by tabs".into(),
            ));
        };
        if !crate::sql::is_identifier(table) {
            return Err(problem(format!("invalid table name {table:?}")));
        }
        let columns = fields
            .map(|field| {
                let (name, kind) = field
                    .split_once(':')
                    .filter(|(name, _)| crate::sql::is_identifier(name))
                    .ok_or_else(|| problem(format!("expected column:type, found {field:?}")))?;
                let data_type = match kind {
                    "int64" => DataType::Int64,
                    "text" => DataType::Text,
                    _ => return Err(problem(format!("unknown column type {kind:?}"))),
                };
                Ok(Column::new(name, data_type))
            })
            .collect::<Result<_, _>>()?;
        let schema = Schema::new(columns).map_err(|error| problem(error.to_string()))?;
        let data = load_csv(base.join(file), schema)?;
        catalog
            .insert(table, data)
            .map_err(|error| problem(error.to_string()))?;
    }
    Ok(catalog)
}
