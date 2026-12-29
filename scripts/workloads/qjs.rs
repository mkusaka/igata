// Reference tag representations from the same guest under Node WebAssembly.
use igata_guest::{Instance, Limits};

#[test]
fn value_tags() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    let values = [
        (vm.export_JS_NewNull().unwrap(), 8589934592, [0, 1, 0, 0]),
        (
            vm.export_JS_NewUndefined().unwrap(),
            12884901888,
            [0, 0, 0, 1],
        ),
        (
            vm.export_QJS_NewBool(0, 1).unwrap(),
            4294967297,
            [1, 0, 0, 0],
        ),
        (vm.export_QJS_NewInt32(0, 42).unwrap(), 42, [0, 0, 1, 0]),
        (
            vm.export_QJS_NewFloat64(0, std::f64::consts::PI.to_bits() as i64)
                .unwrap(),
            -4606863623438717672,
            [0, 0, 1, 0],
        ),
    ];
    for (value, bits, types) in values {
        assert_eq!(value, bits);
        assert_eq!(
            [
                vm.export_QJS_IsBool(value).unwrap(),
                vm.export_QJS_IsNull(value).unwrap(),
                vm.export_QJS_IsNumber(value).unwrap(),
                vm.export_QJS_IsUndefined(value).unwrap()
            ],
            types
        );
    }
}
