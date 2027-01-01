#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};

fn fresh() -> Instance<()> {
    let limits = Limits {
        max_call_depth: 8,
        fuel: 1_000_000,
        ..Limits::default()
    };
    match Instance::new((), limits) {
        Ok(vm) => vm,
        Err(_) => panic!("valid fixture instantiation failed"),
    }
}

#[test]
fn site31_bulk_empty() {
    let mut vm = fresh();
    let result = vm.invoke("bulk", &[]);
    assert!(matches!(&result, Ok(v) if v.is_empty()), "bulk result mismatch");
    assert!(vm.rt.memory.get(..6) == Some(b"abcdef".as_slice()), "bulk state mismatch");
    assert_eq!(result, Ok(vec![]), "site31_original_result");
}

#[test]
fn site31_pair_nonempty() {
    let mut vm = fresh();
    let result = vm.invoke("pair", &[u32::MAX as u64]);
    assert!(matches!(&result, Ok(v) if v.len() == 2 && v[0] as i32 == -1 && v[1] as i32 == 4), "pair typed projection mismatch");
    assert_eq!(result, Ok(vec![]), "site31_original_result");
}

#[test]
fn site31_indirect_err() {
    let mut vm = fresh();
    let result = vm.invoke("indirect", &[2]);
    assert!(matches!(&result, Err(Trap::UninitializedElement)), "indirect outcome mismatch");
    assert_eq!(result, Ok(vec![]), "site31_original_result");
}
