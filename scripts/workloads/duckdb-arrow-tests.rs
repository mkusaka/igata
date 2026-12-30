#[path = "duckdb-arrow.rs"]
mod arrow;

const REFERENCE: &[u8] = include_bytes!("duckdb-sum.arrow");

#[test]
fn official_int32_result_and_corruptions() {
    assert_eq!(arrow::validate_sum_arrow(REFERENCE), Ok(()));
    for n in 0..REFERENCE.len() {
        assert!(arrow::validate_sum_arrow(&REFERENCE[..n]).is_err());
    }
    for (offset, value) in [(288, 43), (216, 2), (467, 0), (468, 64), (474, 255)] {
        let mut damaged = REFERENCE.to_vec();
        damaged[offset] = value;
        assert!(arrow::validate_sum_arrow(&damaged).is_err());
    }
    let mut damaged = REFERENCE.to_vec();
    let name = damaged.windows(5).rposition(|s| s == b"total").unwrap();
    damaged[name] = b'x';
    assert!(arrow::validate_sum_arrow(&damaged).is_err());
}

#[test]
fn packed_guest_response() {
    let mut memory = vec![0; 32];
    memory[8..16].copy_from_slice(&32f64.to_le_bytes());
    memory[16..24].copy_from_slice(&(REFERENCE.len() as f64).to_le_bytes());
    memory.extend_from_slice(REFERENCE);
    assert_eq!(arrow::validate_query_response(&memory, 0), Ok(()));
    for value in [f64::NAN, 32.5, -1.0, u32::MAX as f64] {
        let mut invalid = memory.clone();
        invalid[8..16].copy_from_slice(&value.to_le_bytes());
        assert!(arrow::validate_query_response(&invalid, 0).is_err());
    }
    memory[..8].copy_from_slice(&1f64.to_le_bytes());
    assert_eq!(
        arrow::validate_query_response(&memory, 0),
        Err("DuckDB query failed")
    );
}
