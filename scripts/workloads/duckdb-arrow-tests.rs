#[path = "duckdb-arrow.rs"]
mod duckdb_arrow;
#[path = "duckdb-query.rs"]
mod duckdb_query;

const REFERENCE: &[u8] = include_bytes!("duckdb-sum.arrow");

#[test]
fn official_int32_result_and_corruptions() {
    assert_eq!(duckdb_arrow::validate_sum_arrow(REFERENCE), Ok(()));
    for n in 0..REFERENCE.len() {
        assert!(duckdb_arrow::validate_sum_arrow(&REFERENCE[..n]).is_err());
    }
    for (offset, value) in [(288, 43), (216, 2), (467, 0), (468, 64), (474, 255)] {
        let mut damaged = REFERENCE.to_vec();
        damaged[offset] = value;
        assert!(duckdb_arrow::validate_sum_arrow(&damaged).is_err());
    }
    let mut damaged = REFERENCE.to_vec();
    let name = damaged.windows(5).rposition(|s| s == b"total").unwrap();
    damaged[name] = b'x';
    assert!(duckdb_arrow::validate_sum_arrow(&damaged).is_err());
}

#[test]
fn packed_guest_response() {
    let mut memory = vec![0; 32];
    memory[8..16].copy_from_slice(&32f64.to_le_bytes());
    memory[16..24].copy_from_slice(&(REFERENCE.len() as f64).to_le_bytes());
    memory.extend_from_slice(REFERENCE);
    assert_eq!(duckdb_arrow::validate_query_response(&memory, 0), Ok(()));
    for value in [f64::NAN, 32.5, -1.0, u32::MAX as f64] {
        let mut invalid = memory.clone();
        invalid[8..16].copy_from_slice(&value.to_le_bytes());
        assert!(duckdb_arrow::validate_query_response(&invalid, 0).is_err());
    }
    memory[..8].copy_from_slice(&1f64.to_le_bytes());
    assert_eq!(
        duckdb_arrow::validate_query_response(&memory, 0),
        Err("DuckDB query failed")
    );
}

struct Fake {
    memory: Vec<u8>,
    phase: usize,
    corrupt: bool,
}
impl duckdb_query::Guest for Fake {
    fn memory(&mut self) -> &mut [u8] {
        &mut self.memory
    }

    fn invoke(&mut self, name: &str, args: &[u64]) -> Result<Vec<u64>, String> {
        self.phase += 1;
        Ok(match self.phase {
            1 if name == "duckdb_web_connect" && args.is_empty() => vec![99],
            2 if name == "malloc" => {
                let len = include_str!("duckdb-sum.sql").trim_end().len();
                assert_eq!(args, &[24 + len as u64]);
                vec![8]
            }
            3 if name == "duckdb_web_query_run_buffer" => {
                assert_eq!(args.len(), 4);
                assert_eq!(&args[..3], &[8, 99, 32]);
                let sql = include_str!("duckdb-sum.sql").trim_end();
                assert_eq!(&self.memory[32..32 + args[3] as usize], sql.as_bytes());
                self.memory[16..24].copy_from_slice(&1024f64.to_le_bytes());
                self.memory[24..32].copy_from_slice(&(REFERENCE.len() as f64).to_le_bytes());
                self.memory[1024..1024 + REFERENCE.len()].copy_from_slice(REFERENCE);
                if self.corrupt {
                    self.memory[1024 + 288] = 43;
                }
                vec![]
            }
            4 if name == "duckdb_web_clear_response" && args.is_empty() => {
                self.memory[1024..].fill(0);
                vec![]
            }
            5 if name == "free" && args == [8] => vec![],
            6 if name == "duckdb_web_disconnect" && args == [99] => vec![],
            _ => panic!("unexpected guest call at phase {}: {name}", self.phase),
        })
    }
}

#[test]
fn validated_before_clear_and_released_on_failed_validation() {
    for corrupt in [false, true] {
        let mut guest = Fake {
            memory: vec![0; 2048],
            phase: 0,
            corrupt,
        };
        let result = duckdb_query::run(&mut guest);
        if corrupt {
            assert_eq!(result, Err("expected Int32 value 42".into()));
        } else {
            assert_eq!(result, Ok(()));
        }
        assert_eq!(guest.phase, 6);
    }
}
