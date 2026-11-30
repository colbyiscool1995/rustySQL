use crate::value::Value;

//scan over rows
pub trait Cursor<'a> {
    fn is_end(&self) -> bool;
    fn current(&self) -> Result<&'a [Value], String>;
    fn advance(&mut self) -> Result<(), String>;
}

pub struct TableCursor<'a>{
    rows: &'a [Vec<Value>],
    pos: usize,
}

impl<'a> TableCursor<'a> {
    pub fn new(rows: &'a [Vec<Value>]) -> Self {
        Self {rows, pos: 0}
    }
}

impl<'a> Cursor<'a> for TableCursor<'a> {
    fn is_end(&self) -> bool {
        self.pos >= self.rows.len()
    }

    fn current(&self) -> Result<&'a [Value], String> {
        self.rows
        .get(self.pos)
        .map(|row| row.as_slice())
        .ok_or_else(|| "Cursor is at end of table".to_string())
    }

    fn advance(&mut self) -> Result<(), String> {
        if self.is_end() {
            return Err("Cannot advance past end of table".to_string());
        }
        self.pos += 1;
        Ok(())
    }
}
