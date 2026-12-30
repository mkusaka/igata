//! Validate the original pinned DuckDB query's single Int32 Arrow result.
type Check<T> = Result<T, &'static str>;

fn expect(ok: bool, reason: &'static str) -> Check<()> {
    ok.then_some(()).ok_or(reason)
}

fn span(data: &[u8], pos: usize, len: usize) -> Check<&[u8]> {
    data.get(pos..pos.checked_add(len).ok_or("offset overflow")?)
        .ok_or("out-of-bounds data")
}

fn bytes<const N: usize>(data: &[u8], pos: usize) -> Check<[u8; N]> {
    span(data, pos, N)?.try_into().map_err(|_| "invalid scalar")
}

fn word(data: &[u8], pos: usize) -> Check<usize> {
    Ok(u32::from_le_bytes(bytes(data, pos)?) as usize)
}

fn wide(data: &[u8], pos: usize) -> Check<usize> {
    usize::try_from(i64::from_le_bytes(bytes(data, pos)?)).map_err(|_| "invalid length or offset")
}

fn follow(data: &[u8], pos: usize) -> Check<usize> {
    let distance = word(data, pos)?;
    expect(distance >= 4, "invalid relative offset")?;
    pos.checked_add(distance).ok_or("offset overflow")
}

struct Table<'a> {
    data: &'a [u8],
    pos: usize,
    len: usize,
    fields: &'a [u8],
}

impl<'a> Table<'a> {
    fn new(data: &'a [u8], pos: usize) -> Check<Self> {
        let delta = i32::from_le_bytes(bytes(data, pos)?);
        let vtable = if delta > 0 {
            pos.checked_sub(delta as usize)
        } else {
            pos.checked_add(delta.unsigned_abs() as usize)
        }
        .ok_or("invalid vtable offset")?;
        let header = span(data, vtable, 4)?;
        let size = u16::from_le_bytes(bytes(header, 0)?) as usize;
        let len = u16::from_le_bytes(bytes(header, 2)?) as usize;
        expect(
            delta != 0 && size >= 4 && size % 2 == 0 && len >= 4,
            "invalid table sizes",
        )?;
        span(data, pos, len)?;
        Ok(Self {
            data,
            pos,
            len,
            fields: &span(data, vtable, size)?[4..],
        })
    }

    fn root(data: &'a [u8]) -> Check<Self> {
        Self::new(data, follow(data, 0)?)
    }

    fn field(&self, index: usize, size: usize) -> Check<Option<usize>> {
        let Some(field) = self.fields.get(index * 2..index * 2 + 2) else {
            return Ok(None);
        };
        let offset = u16::from_le_bytes(bytes(field, 0)?) as usize;
        if offset == 0 {
            return Ok(None);
        }
        expect(
            offset >= 4 && offset + size <= self.len,
            "invalid field offset",
        )?;
        Ok(Some(self.pos + offset))
    }

    fn scalar<const N: usize>(&self, index: usize) -> Check<[u8; N]> {
        self.field(index, N)?
            .map_or(Ok([0; N]), |pos| bytes(self.data, pos))
    }

    fn pointer(&self, index: usize) -> Check<Option<usize>> {
        self.field(index, 4)?
            .map(|pos| follow(self.data, pos))
            .transpose()
    }

    fn child(&self, index: usize) -> Check<Self> {
        Self::new(self.data, self.pointer(index)?.ok_or("missing table")?)
    }

    fn vector(&self, index: usize, stride: usize) -> Check<&'a [u8]> {
        let Some(pos) = self.pointer(index)? else {
            return Ok(&[]);
        };
        let len = word(self.data, pos)?
            .checked_mul(stride)
            .ok_or("vector overflow")?;
        span(self.data, pos + 4, len)
    }
}

/// Read the packed 24-byte response before clearing the guest's result buffer.
pub fn validate_query_response(memory: &[u8], response: u32) -> Check<()> {
    let reply = span(memory, response as usize, 24)?;
    expect(
        f64::from_le_bytes(bytes(reply, 0)?) == 0.0,
        "DuckDB query failed",
    )?;
    let wasm32 = |pos| {
        let value = f64::from_le_bytes(bytes(reply, pos)?);
        expect(
            (0.0..=u32::MAX as f64).contains(&value) && value.fract() == 0.0,
            "invalid response address or length",
        )?;
        Ok::<_, &'static str>(value as u32 as usize)
    };
    validate_sum_arrow(span(memory, wasm32(8)?, wasm32(16)?)?)
}

pub fn validate_sum_arrow(file: &[u8]) -> Check<()> {
    expect(
        file.starts_with(b"ARROW1\0\0") && file.ends_with(b"ARROW1"),
        "invalid Arrow file magic",
    )?;
    let footer_end = file.len() - 10;
    let footer_start = footer_end
        .checked_sub(word(file, footer_end)?)
        .filter(|&start| start >= 8)
        .ok_or("invalid footer length")?;
    let footer = Table::root(&file[footer_start..footer_end])?;
    expect(
        footer.scalar::<2>(0)? == [4, 0] && footer.vector(2, 24)?.is_empty(),
        "expected V5 without dictionaries",
    )?;
    let schema = footer.child(1)?;
    expect(
        schema.scalar::<2>(0)? == [0, 0] && schema.vector(1, 4)?.len() == 4,
        "expected one little-endian field",
    )?;
    let fields = schema.pointer(1)?.ok_or("missing fields")?;
    let field = Table::new(schema.data, follow(schema.data, fields + 4)?)?;
    expect(
        field.vector(0, 1)? == b"total"
            && field.scalar::<1>(2)? == [2]
            && field.pointer(4)?.is_none()
            && field.vector(5, 4)?.is_empty(),
        "expected plain integer field total",
    )?;
    let int = field.child(3)?;
    expect(
        int.scalar::<4>(0)? == 32i32.to_le_bytes() && int.scalar::<1>(1)? == [1],
        "expected signed Int32",
    )?;

    let block = footer.vector(3, 24)?;
    expect(block.len() == 24, "expected one record batch")?;
    let offset = wide(block, 0)?;
    let metadata = word(block, 8)?;
    let size = wide(block, 16)?;
    expect(offset >= 8 && metadata >= 8, "invalid record block")?;
    let contents = &file[..footer_start];
    let header = span(contents, offset, metadata)?;
    expect(
        word(header, 0)? == u32::MAX as usize && word(header, 4)? == metadata - 8,
        "invalid message prefix",
    )?;
    let message = Table::root(&header[8..])?;
    expect(
        message.scalar::<2>(0)? == [4, 0]
            && message.scalar::<1>(1)? == [3]
            && i64::from_le_bytes(message.scalar(3)?) == size as i64,
        "invalid record batch message",
    )?;
    let batch = message.child(2)?;
    expect(
        i64::from_le_bytes(batch.scalar(0)?) == 1
            && batch.pointer(3)?.is_none()
            && batch.vector(4, 8)?.is_empty(),
        "expected one uncompressed row",
    )?;
    let node = batch.vector(1, 16)?;
    expect(
        node.len() == 16 && wide(node, 0)? == 1 && wide(node, 8)? == 0,
        "expected one non-null value",
    )?;
    let buffers = batch.vector(2, 16)?;
    expect(buffers.len() == 32, "expected two buffers")?;
    let body = span(contents, offset + metadata, size)?;
    let validity_offset = wide(buffers, 0)?;
    let validity = span(body, validity_offset, wide(buffers, 8)?)?;
    let value = wide(buffers, 16)?;
    let value_len = wide(buffers, 24)?;
    let value_bytes = span(body, value, value_len)?;
    expect(
        validity.is_empty()
            || (validity.len() == 1
                && validity[0] & 1 == 1
                && (validity_offset < value || validity_offset >= value + value_len)),
        "invalid validity bitmap",
    )?;
    expect(
        value_bytes == 42i32.to_le_bytes(),
        "expected Int32 value 42",
    )
}
