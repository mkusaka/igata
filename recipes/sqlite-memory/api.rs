//! In-memory SQL example. The generated resource guard owns the connection.
use crate::{
    Host, Instance,
    bindings::{Error, Handle_db_open},
};

#[derive(Debug)]
pub enum DatabaseError {
    Open,
    Input,
    Guest(Error),
}
impl From<Error> for DatabaseError {
    fn from(error: Error) -> Self {
        Self::Guest(error)
    }
}

pub struct Database<'a, H: Host>(Handle_db_open<'a, H>);

impl<'a, H: Host> Database<'a, H> {
    pub fn open(vm: &'a mut Instance<H>) -> Result<Self, DatabaseError> {
        Handle_db_open::new(vm)?
            .map(Self)
            .ok_or(DatabaseError::Open)
    }
    fn copy_sql(&mut self, sql: &str) -> Result<(), DatabaseError> {
        if sql.len() >= 4096 || sql.as_bytes().contains(&0) {
            return Err(DatabaseError::Input);
        }
        let ptr = self.0.call_db_buffer()?;
        self.0.with(|vm, _| {
            let memory = vm
                .rt
                .memory
                .get_mut(ptr.0 as usize..)
                .and_then(|s| s.get_mut(..4096))
                .ok_or(DatabaseError::Input)?;
            memory[..sql.len()].copy_from_slice(sql.as_bytes());
            memory[sql.len()] = 0;
            Ok(())
        })
    }
    pub fn execute(&mut self, sql: &str) -> Result<(), DatabaseError> {
        self.copy_sql(sql)?;
        Ok(self.0.call_db_execute()?)
    }
    /// Select the first integer column of the first row of the first statement.
    pub fn query_i64(&mut self, sql: &str) -> Result<i64, DatabaseError> {
        self.copy_sql(sql)?;
        self.0.call_db_query()?;
        Ok(self.0.call_db_value()?)
    }
}
