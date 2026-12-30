use super::duckdb_arrow::validate_query_response;

const SQL: &str = include_str!("duckdb-sum.sql");

pub(super) trait Guest {
    fn invoke(&mut self, name: &str, args: &[u64]) -> Result<Vec<u64>, String>;
    fn memory(&mut self) -> &mut [u8];
}

fn i32_result(guest: &mut impl Guest, name: &str, args: &[u64]) -> Result<u32, String> {
    let results = guest.invoke(name, args)?;
    let [value] = results.as_slice() else {
        return Err(format!("{name}: expected one Wasm32 result"));
    };
    u32::try_from(*value).map_err(|_| format!("{name}: result exceeds Wasm32"))
}

fn no_result(guest: &mut impl Guest, name: &str, args: &[u64]) -> Result<(), String> {
    if guest.invoke(name, args)?.is_empty() {
        Ok(())
    } else {
        Err(format!("{name}: unexpected return value"))
    }
}

pub(super) fn run(guest: &mut impl Guest) -> Result<(), String> {
    let query = SQL.trim_end().as_bytes();
    let connection = i32_result(guest, "duckdb_web_connect", &[])?;
    if connection == 0 {
        return Err("duckdb_web_connect returned a null handle".into());
    }
    const RESPONSE_SIZE: u32 = 24;
    let allocation = i32_result(
        guest,
        "malloc",
        &[u64::from(RESPONSE_SIZE) + query.len() as u64],
    )?;
    if allocation == 0 || allocation % 8 != 0 {
        return Err("malloc returned a null or unaligned response buffer".into());
    }
    let query_offset = allocation
        .checked_add(RESPONSE_SIZE)
        .ok_or("query address overflow")?;
    guest
        .memory()
        .get_mut(query_offset as usize..)
        .and_then(|tail| tail.get_mut(..query.len()))
        .ok_or("query buffer outside guest memory")?
        .copy_from_slice(query);
    guest.memory()[allocation as usize..query_offset as usize].fill(0);
    no_result(
        guest,
        "duckdb_web_query_run_buffer",
        &[
            allocation.into(),
            connection.into(),
            query_offset.into(),
            query.len() as u64,
        ],
    )?;
    let validated = validate_query_response(guest.memory(), allocation);
    no_result(guest, "duckdb_web_clear_response", &[])?;
    no_result(guest, "free", &[allocation.into()])?;
    no_result(guest, "duckdb_web_disconnect", &[connection.into()])?;
    validated.map_err(str::to_owned)
}
