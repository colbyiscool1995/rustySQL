use std::cmp::Ordering;

use crate::database::{ColumnSpec, Database, TableSchema};
use crate::parser::{
    BinaryOp, CreateTableStatement, DataType, DeleteStatement, Expr, InsertStatement, SelectItem,
    SelectStatement, Statement, UnaryOp,
};
use crate::value::{Value, compare_values};
use crate::cursor::{Cursor, TableCursor};

// Public api for executing statements against the database

#[derive(Debug)]
pub enum ExecuteResult {
    CreateTable {
        name: String,
    },
    Insert {
        count: usize,
    },
    Delete {
        count: usize,
    },
    Select {
        rows: Vec<Vec<Value>>,
        columns: Vec<String>,
    },
}

pub fn execute_statement(db: &mut Database, stmt: &Statement) -> Result<ExecuteResult, String> {
    match stmt {
        Statement::Select(s) => execute_select(s, db),
        Statement::Insert(s) => execute_insert(s, db),
        Statement::Delete(s) => execute_delete(s, db),
        Statement::CreateTable(s) => execute_create_table(s, db),
    }
}

//Statement execution functions
fn execute_create_table(
    stmt: &CreateTableStatement,
    db: &mut Database,
) -> Result<ExecuteResult, String> {
    let schema = TableSchema {
        name: stmt.table.to_string(),
        columns: stmt
            .columns
            .iter()
            .map(|col| ColumnSpec {
                name: col.name.to_string(),
                data_type: col.data_type.clone(),
            })
            .collect(),
    };
    let name = schema.name.clone();
    db.create_table(schema)?;
    Ok(ExecuteResult::CreateTable { name })
}

fn execute_insert(stmt: &InsertStatement, db: &mut Database) -> Result<ExecuteResult, String> {
    let table = db.get_table_mut(&stmt.table)?;
    let schema = table.schema.clone();

    let target: Vec<usize> = if stmt.columns.is_empty() {
        (0..schema.columns.len()).collect()
    } else {
        stmt.columns
            .iter()
            .map(|name| {
                schema.column_index(name).ok_or_else(|| {
                    format!("Unknown Column \"{}\" in table \"{}\"", name, schema.name)
                })
            })
            .collect::<Result<Vec<_>, _>>()?
    };

    if stmt.values.len() != target.len() {
        return Err(format!(
            "Table \"{}\" has {} columns but {} values were supplied",
            schema.name,
            target.len(),
            stmt.values.len()
        ));
    }

    let mut row = vec![Value::Null; schema.columns.len()];
    for (idx, expr) in target.iter().zip(&stmt.values) {
        let value = eval_expr(expr, &[], &schema)?;
        row[*idx] = coerce(value, &schema.columns[*idx].data_type)?;
    }
    table.rows.push(row);
    Ok(ExecuteResult::Insert { count: 1 })
}

enum OutCell<'a> {
    Column { header: String, index: usize },
    Expr { expr: &'a Expr<'a> },
}

fn execute_select(stmt: &SelectStatement, db: &Database) -> Result<ExecuteResult, String> {
    let table = db.get_table(&stmt.table)?;
    let schema = &table.schema;

    let mut cursor = TableCursor::new(&table.rows);
    let mut matched: Vec<&[Value]> = Vec::new();
    while !cursor.is_end() {
        let row = cursor.current()?;
        let keep = match &stmt.where_clause {
            Some(expr) => eval_expr(expr, row, schema)?.truthy(),
            None => true
        };
        if keep {
            matched.push(row);
        }

        cursor.advance()?;
    }

    let mut cells: Vec<OutCell> = Vec::new();
    for item in &stmt.columns {
        match item {
            SelectItem::Wildcard => {
                for (i, c) in schema.columns.iter().enumerate() {
                    cells.push(OutCell::Column {
                        header: c.name.clone(),
                        index: i,
                    });
                }
            }
            SelectItem::Column(name) => {
                let index = schema.column_index(name).ok_or_else(|| {
                    format!("Unknown column \"{}\" in table \"{}\"", name, schema.name)
                })?;
                cells.push(OutCell::Column {
                    header: name.to_string(),
                    index,
                });
            }
            SelectItem::Expr(expr) => {
                cells.push(OutCell::Expr { expr });
            }
        }
    }

    let columns: Vec<String> = cells
        .iter()
        .map(|cell| match cell {
            OutCell::Column { header, .. } => header.clone(),
            OutCell::Expr { .. } => "?".to_string(),
        })
        .collect();

    let mut rows = Vec::new();
    for row in matched {
        let mut out = Vec::with_capacity(cells.len());
        for cell in &cells {
            match cell {
                OutCell::Column { index, .. } => out.push(row[*index].clone()),
                OutCell::Expr { expr } => out.push(eval_expr(expr, row, schema)?),
            }
        }
        rows.push(out);
    }

    Ok(ExecuteResult::Select { rows, columns })
}
//expression evaluation functions
pub fn eval_expr(expr: &Expr, row: &[Value], schema: &TableSchema) -> Result<Value, String> {
    match expr {
        Expr::Identifer(name) => {
            let idx = schema.column_index(name).ok_or_else(|| {
                format!("Unknown Column \"{}\" in table \"{}\"", name, schema.name)
            })?;
            row.get(idx)
                .cloned()
                .ok_or_else(|| format!("Column index for \"{}\" is out of bounds", name))
        }
        Expr::Integer(n) => Ok(Value::Integer(*n)),
        Expr::Float(f) => Ok(Value::Float(*f)),
        Expr::StringLiteral(s) => Ok(Value::String(s.to_string())),
        Expr::Boolean(b) => Ok(Value::Boolean(*b)),
        Expr::Null => Ok(Value::Null),

        Expr::Unary { op, expr } => {
            let v = eval_expr(expr, row, schema)?;
            match op {
                UnaryOp::Not => Ok(Value::Boolean(!v.truthy())),
                UnaryOp::Minus => match v {
                    Value::Integer(n) => Ok(Value::Integer(-n)),
                    Value::Float(f) => Ok(Value::Float(-f)),
                    other => Err(format!("Cannot negate {}", other.type_name())),
                },
            }
        }

        Expr::Binary { left, op, right } => match op {
            BinaryOp::And => {
                if !eval_expr(left, row, schema)?.truthy() {
                    return Ok(Value::Boolean(false));
                }
                Ok(Value::Boolean(eval_expr(right, row, schema)?.truthy()))
            }
            BinaryOp::Or => {
                if eval_expr(left, row, schema)?.truthy() {
                    return Ok(Value::Boolean(true));
                }
                Ok(Value::Boolean(eval_expr(right, row, schema)?.truthy()))
            }
            _ => {
                let l = eval_expr(left, row, schema)?;
                let r = eval_expr(right, row, schema)?;
                match op {
                    BinaryOp::Plus | BinaryOp::Minus | BinaryOp::Multiply | BinaryOp::Divide => {
                        arithmetic(op, &l, &r)
                    }
                    _ => compare(op, &l, &r),
                }
            }
        },
    }
}

fn execute_delete(stmt: &DeleteStatement, db: &mut Database) -> Result<ExecuteResult, String> {
    //decide the fate of every row BEFORE mutating
    let flags: Vec<bool> = {
        let table = db.get_table(&stmt.table)?;
        table
            .rows
            .iter()
            .map(|row| match &stmt.where_clause {
                Some(expr) => eval_expr(expr, row, &table.schema).map(|v| v.truthy()),
                None => Ok(true),
            })
            .collect::<Result<Vec<_>, _>>()?
    };

    //drop condemned rows.
    let table = db.get_table_mut(&stmt.table)?;
    let mut kept = Vec::with_capacity(table.rows.len());
    let mut deleted = 0usize;
    for (row, condemned) in table.rows.drain(..).zip(flags) {
        if condemned {
            deleted += 1;
        } else {
            kept.push(row);
        }
    }
    table.rows = kept;

    Ok(ExecuteResult::Delete { count: deleted })
}

fn compare(op: &BinaryOp, l: &Value, r: &Value) -> Result<Value, String> {
    if matches!(l, Value::Null) || matches!(r, Value::Null) {
        return Ok(Value::Null);
    }

    let ord: Ordering = compare_values(l, r)?;
    let b = match op {
        BinaryOp::Equal => ord == Ordering::Equal,
        BinaryOp::NotEqual => ord != Ordering::Equal,
        BinaryOp::LessThan => ord == Ordering::Less,
        BinaryOp::LessEqual => ord != Ordering::Greater,
        BinaryOp::GreaterThan => ord == Ordering::Greater,
        BinaryOp::GreaterEqual => ord != Ordering::Less,
        _ => unreachable!("compare() called with non-comparison operator"),
    };
    Ok(Value::Boolean(b))
}

fn arithmetic(op: &BinaryOp, l: &Value, r: &Value) -> Result<Value, String> {
    //SQL arithmetic Null yeilds Null
    if matches!(l, Value::Null) || matches!(r, Value::Null) {
        return Ok(Value::Null);
    }

    match (op, l, r) {
        (BinaryOp::Plus, Value::Integer(a), Value::Integer(b)) => {
            Ok(Value::Integer(a.checked_add(*b).ok_or("Integer Overflow")?))
        }
        (BinaryOp::Minus, Value::Integer(a), Value::Integer(b)) => {
            Ok(Value::Integer(a.checked_sub(*b).ok_or("Integer Overflow")?))
        }
        (BinaryOp::Multiply, Value::Integer(a), Value::Integer(b)) => {
            Ok(Value::Integer(a.checked_mul(*b).ok_or("Integer Overflow")?))
        }
        (BinaryOp::Divide, Value::Integer(_), Value::Integer(0)) => Err("Division by zero".into()),
        (BinaryOp::Divide, Value::Integer(a), Value::Integer(b)) => Ok(Value::Integer(a / b)),

        _ => {
            let a =
                to_f64(l).ok_or_else(|| format!("Cannot apply {:?} to {}", op, l.type_name()))?;
            let b =
                to_f64(r).ok_or_else(|| format!("Cannot apply {:?} to {}", op, r.type_name()))?;
            let v = match op {
                BinaryOp::Plus => a + b,
                BinaryOp::Minus => a - b,
                BinaryOp::Multiply => a * b,
                BinaryOp::Divide => {
                    if b == 0.0 {
                        return Err("Division by zero".into());
                    }
                    a / b
                }
                _ => unreachable!("arithmetic() called with non-arithmetic operator"),
            };
            Ok(Value::Float(v))
        }
    }
}

fn to_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

//schema validation functions
fn coerce(value: Value, ty: &DataType) -> Result<Value, String> {
    let compatible = match (&value, ty) {
        (Value::Null, _) => true,
        (Value::Integer(_), DataType::Integer | DataType::Float) => true,
        (Value::Float(_), DataType::Float) => true,
        (Value::String(_), DataType::String) => true,
        (Value::Boolean(_), DataType::Boolean) => true,
        _ => false,
    };
    if !compatible {
        return Err(format!(
            "Cannot store value of type {} in column of type {}",
            value.type_name(),
            data_type_name(ty)
        ));
    }

    Ok(match ty {
        DataType::Float => match value {
            Value::Integer(n) => Value::Float(n as f64),
            value => value,
        },
        _ => value,
    })
}

fn data_type_name(ty: &DataType) -> &'static str {
    match ty {
        DataType::Integer => "INTEGER",
        DataType::Float => "FLOAT",
        DataType::String => "STRING",
        DataType::Boolean => "BOOLEAN",
    }
}

// output formatting functions

pub fn print_result(result: &ExecuteResult) {
    match result {
        ExecuteResult::CreateTable { name } => println!("Table created: \"{}\"", name),
        ExecuteResult::Insert { count } => println!("{} row(s) inserted.", count),
        ExecuteResult::Delete { count } => println!("{} row(s) deleted.", count),
        ExecuteResult::Select { rows, columns } => {
            println!("{}", columns.join(" | "));
            for row in rows {
                let cells: Vec<String> = row.iter().map(|v| v.display()).collect();
                println!("{}", cells.join(" | "));
            }
            println!("{} row(s) returned.", rows.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full pipeline: lex → parse → execute — the same path the REPL takes.
    fn run_sql(db: &mut Database, src: &str) -> Result<Vec<ExecuteResult>, String> {
        let tokens = crate::tokenize::Lexer::new(src).tokenize()?;
        let statements = crate::parser::Parser::new(tokens).parse_statements()?;
        statements
            .iter()
            .map(|s| execute_statement(db, s))
            .collect()
    }

    #[test]
    fn create_insert_select_roundtrip() {
        let mut db = Database::new();
        run_sql(
            &mut db,
            "create table users (id integer, name string, age integer);",
        )
        .unwrap();
        run_sql(
            &mut db,
            "insert into users (id, name, age) values (1, 'alice', 34);",
        )
        .unwrap();
        run_sql(
            &mut db,
            "insert into users (id, name, age) values (2, 'bob', 41);",
        )
        .unwrap();

        let results = run_sql(&mut db, "select name, age from users where age > 35;").unwrap();
        match &results[0] {
            ExecuteResult::Select { columns, rows } => {
                assert_eq!(columns, &["name".to_string(), "age".to_string()]);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0][0], Value::String("bob".into()));
                assert_eq!(rows[0][1], Value::Integer(41));
            }
            other => panic!("expected select result, got {:?}", other),
        }
    }

    #[test]
    fn wildcard_select_returns_all_columns() {
        let mut db = Database::new();
        run_sql(&mut db, "create table t (a integer, b string);").unwrap();
        run_sql(&mut db, "insert into t values (7, 'x');").unwrap();

        let results = run_sql(&mut db, "select * from t;").unwrap();
        match &results[0] {
            ExecuteResult::Select { columns, rows } => {
                assert_eq!(columns, &["a".to_string(), "b".to_string()]);
                assert_eq!(rows, &[vec![Value::Integer(7), Value::String("x".into())]]);
            }
            other => panic!("expected select result, got {:?}", other),
        }
    }

    #[test]
    fn where_with_precedence_and_arithmetic() {
        let mut db = Database::new();
        run_sql(&mut db, "create table t (a integer, b integer);").unwrap();
        run_sql(&mut db, "insert into t values (5, 2);").unwrap();
        run_sql(&mut db, "insert into t values (1, 9);").unwrap();

        // a + b * 2 > 8  →  5 + 4 = 9 (match), 1 + 18 = 19 (match) — Multiply binds Plus
        let results = run_sql(&mut db, "select a from t where a + b * 2 > 8;").unwrap();
        match &results[0] {
            ExecuteResult::Select { rows, .. } => assert_eq!(rows.len(), 2),
            other => panic!("expected select result, got {:?}", other),
        }
    }

    #[test]
    fn delete_filters_and_counts() {
        let mut db = Database::new();
        run_sql(&mut db, "create table t (age integer);").unwrap();
        run_sql(&mut db, "insert into t values (20);").unwrap();
        run_sql(&mut db, "insert into t values (40);").unwrap();

        let results = run_sql(&mut db, "delete from t where age < 30;").unwrap();
        match &results[0] {
            ExecuteResult::Delete { count } => assert_eq!(*count, 1),
            other => panic!("expected delete result, got {:?}", other),
        }
        match &run_sql(&mut db, "select * from t;").unwrap()[0] {
            ExecuteResult::Select { rows, .. } => assert_eq!(rows.len(), 1),
            other => panic!("expected select result, got {:?}", other),
        }
    }

    #[test]
    fn insert_type_mismatch_is_caught() {
        let mut db = Database::new();
        run_sql(&mut db, "create table t (id integer);").unwrap();
        let err = run_sql(&mut db, "insert into t values ('oops');").unwrap_err();
        assert!(
            err.contains("STRING") && err.contains("INTEGER"),
            "got: {err}"
        );
    }

    #[test]
    fn unknown_column_and_table_errors() {
        let mut db = Database::new();
        run_sql(&mut db, "create table t (a integer);").unwrap();

        assert!(run_sql(&mut db, "select nope from t;").is_err());
        assert!(run_sql(&mut db, "select a from missing;").is_err());
    }

    #[test]
    fn null_predicate_matches_nothing() {
        let mut db = Database::new();
        run_sql(&mut db, "create table t (a integer);").unwrap();
        run_sql(&mut db, "insert into t values (null);").unwrap();

        // NULL = NULL is "unknown" in SQL — row must not be returned
        let results = run_sql(&mut db, "select * from t where a = null;").unwrap();
        match &results[0] {
            ExecuteResult::Select { rows, .. } => assert!(rows.is_empty()),
            other => panic!("expected select result, got {:?}", other),
        }
    }
}
