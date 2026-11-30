use std::collections::HashMap;

use crate::parser::DataType;
use crate::value::Value;

#[derive(Debug, Clone, PartialEq)]
// Represents a column in a table
pub struct ColumnSpec {
    pub name: String,
    pub data_type: DataType,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<ColumnSpec>,
}

impl TableSchema {
    pub fn column_index(&self, column_name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(column_name))
    }

    pub fn row_width(&self) -> usize {
        self.columns.len()
    }
}

#[derive(Debug, Clone)]
pub struct Table {
    pub schema: TableSchema,
    pub rows: Vec<Vec<Value>>,
}

#[derive(Debug, Default)]
pub struct Database {
    pub tables: HashMap<String, Table>,
}

impl Database {
    pub fn new() -> Self {
        Self::default()
    }

    fn key(name: &str) -> String {
        name.to_ascii_lowercase()
    }

    //register a new table in the database
    // Returns an error if a table with the same name already exists
    pub fn create_table(&mut self, schema: TableSchema) -> Result<(), String> {
        let key = Self::key(&schema.name);
        if self.tables.contains_key(&key) {
            return Err(format!("Table '{}' already exists", schema.name));
        }
        self.tables.insert(
            key,
            Table {
                schema,
                rows: Vec::new(),
            },
        );
        Ok(())
    }

    pub fn get_table(&self, name: &str) -> Result<&Table, String> {
        self.tables
            .get(&Self::key(name))
            .ok_or_else(|| format!("Table \"{}\" does not exist", name))
    }

    pub fn get_table_mut(&mut self, name: &str) -> Result<&mut Table, String> {
        self.tables
            .get_mut(&Self::key(name))
            .ok_or_else(|| format!("Table \"{}\" does not exist", name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema(name: &str, cols: &[(&str, DataType)]) -> TableSchema {
        TableSchema {
            name: name.to_string(),
            columns: cols
                .iter()
                .map(|(n, t)| ColumnSpec {
                    name: n.to_string(),
                    data_type: t.clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn create_and_get_table_case_insensitive() {
        let mut db = Database::new();
        db.create_table(schema(
            "users",
            &[("id", DataType::Integer), ("name", DataType::String)],
        ))
        .unwrap();

        assert!(db.get_table("users").is_ok());
        assert!(db.get_table("USERS").is_ok()); // SQL identifiers are case-insensitive
        assert!(db.get_table("Users").is_ok());
    }

    #[test]
    fn duplicate_table_name_fails() {
        let mut db = Database::new();
        db.create_table(schema("users", &[("id", DataType::Integer)]))
            .unwrap();
        assert!(
            db.create_table(schema("USERS", &[("id", DataType::Integer)]))
                .is_err()
        );
    }

    #[test]
    fn missing_table_mentions_name() {
        let db = Database::new();
        let err = db.get_table("nope").unwrap_err();
        assert!(err.contains("nope"));
    }

    #[test]
    fn column_index_lookup() {
        let s = schema(
            "t",
            &[
                ("id", DataType::Integer),
                ("name", DataType::String),
                ("age", DataType::Integer),
            ],
        );
        assert_eq!(s.column_index("id"), Some(0));
        assert_eq!(s.column_index("AGE"), Some(2)); // case-insensitive
        assert_eq!(s.column_index("nope"), None);
    }

    #[test]
    fn rows_roundtrip() {
        let mut db = Database::new();
        db.create_table(schema(
            "t",
            &[("id", DataType::Integer), ("name", DataType::String)],
        ))
        .unwrap();

        let table = db.get_table_mut("t").unwrap();
        table
            .rows
            .push(vec![Value::Integer(1), Value::String("a".into())]);
        table.rows.push(vec![Value::Integer(2), Value::Null]);

        let table = db.get_table("t").unwrap();
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[1][1], Value::Null);
        assert_eq!(table.schema.column_index("name"), Some(1));
    }
}
