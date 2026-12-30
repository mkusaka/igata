//! In-memory SQL example. The generated resource guard owns the connection.
use crate::{
    Host, Instance,
    bindings::{Error, Handle_db_open},
};

const BUFFER_BYTES: usize = 4096;
const HEADER_BYTES: usize = 8;

#[derive(Debug, PartialEq)]
pub enum Value {
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
    Null,
}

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
        if sql.len() >= BUFFER_BYTES || sql.as_bytes().contains(&0) {
            return Err(DatabaseError::Input);
        }
        let ptr = self.0.call_db_buffer()?;
        self.0.with(|vm, _| {
            let memory = vm
                .rt
                .memory
                .get_mut(ptr.0 as usize..)
                .and_then(|s| s.get_mut(..BUFFER_BYTES))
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

    /// Execute one read-only statement and return all of its rows.
    /// Results exceeding the guest buffer return a SQLite error.
    pub fn query(&mut self, sql: &str) -> Result<Vec<Vec<Value>>, DatabaseError> {
        self.copy_sql(sql)?;
        self.0.call_db_rows()?;
        let ptr = self.0.call_db_buffer()?;
        self.0.with(|vm, _| {
            let bytes = ptr
                .bytes(&vm.rt.memory, BUFFER_BYTES)
                .ok_or(Error::Signature)?;
            Ok(decode_rows(bytes)?)
        })
    }
}

fn take<'a>(input: &mut &'a [u8], size: usize) -> Result<&'a [u8], Error> {
    let (bytes, rest) = input.split_at_checked(size).ok_or(Error::Signature)?;
    *input = rest;
    Ok(bytes)
}

fn fixed<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], Error> {
    take(input, N)?.try_into().map_err(|_| Error::Signature)
}

fn read_len(input: &mut &[u8]) -> Result<usize, Error> {
    usize::try_from(u32::from_le_bytes(fixed(input)?)).map_err(|_| Error::Signature)
}

fn decode_rows(buffer: &[u8]) -> Result<Vec<Vec<Value>>, Error> {
    let mut header = buffer;
    let used = read_len(&mut header)?;
    let width = read_len(&mut header)?;
    if used > BUFFER_BYTES || width == 0 || width > BUFFER_BYTES - HEADER_BYTES {
        return Err(Error::Signature);
    }
    let mut bytes = buffer.get(HEADER_BYTES..used).ok_or(Error::Signature)?;

    let mut rows = Vec::new();
    while !bytes.is_empty() {
        // Every column consumes at least its tag. Do not allocate a row
        // for a width that cannot fit in the remaining payload.
        if width > bytes.len() {
            return Err(Error::Signature);
        }
        let mut row = Vec::with_capacity(width);
        for _ in 0..width {
            let [tag] = fixed(&mut bytes)?;
            let value = match tag {
                1 => Value::Integer(i64::from_le_bytes(fixed(&mut bytes)?)),
                2 => Value::Real(f64::from_bits(u64::from_le_bytes(fixed(&mut bytes)?))),
                3 | 4 => {
                    let len = read_len(&mut bytes)?;
                    let payload = take(&mut bytes, len)?;
                    if tag == 3 {
                        let text = std::str::from_utf8(payload).map_err(|_| Error::Signature)?;
                        Value::Text(text.into())
                    } else {
                        Value::Blob(payload.to_vec())
                    }
                }
                5 => Value::Null,
                _ => return Err(Error::Signature),
            };
            row.push(value);
        }
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result_bytes(width: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = ((HEADER_BYTES + payload.len()) as u32).to_le_bytes().to_vec();
        bytes.extend(width.to_le_bytes());
        bytes.extend(payload);
        bytes
    }

    #[test]
    fn rejects_invalid_query_buffers() {
        let cases = [
            vec![8, 0, 0, 0],                         // truncated header
            vec![7, 0, 0, 0, 1, 0, 0, 0],            // size excludes part of the header
            vec![9, 0, 0, 0, 1, 0, 0, 0],            // size exceeds available data
            vec![1, 16, 0, 0, 1, 0, 0, 0],           // size exceeds buffer capacity
            result_bytes(u32::MAX, &[]),              // impossible width
            result_bytes(0, &[]),                     // zero width
            result_bytes(2, &[5]),                    // incomplete row
            result_bytes(1, &[0]),                    // unknown tag
            result_bytes(1, &[1, 0]),                 // truncated integer
            result_bytes(1, &[2, 0]),                 // truncated float
            result_bytes(1, &[3, 0]),                 // truncated length
            result_bytes(1, &[4, 255, 255, 255, 255]), // length exceeds payload
            result_bytes(1, &[3, 1, 0, 0, 0, 255]),   // invalid UTF-8
        ];
        for bytes in cases {
            assert!(matches!(decode_rows(&bytes), Err(Error::Signature)));
        }
    }
}
