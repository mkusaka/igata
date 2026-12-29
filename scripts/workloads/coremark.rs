use igata_guest::{Host, Instance, Limits, Trap};
#[derive(Default)]
struct Clock(u64);
impl Host for Clock {
    fn call(&mut self, m: &str, n: &str, p: &[u64], _: &mut [u8]) -> Result<Vec<u64>, Trap> {
        assert_eq!((m, n, p), ("env", "clock_ms", &[][..]));
        self.0 += 15000;
        Ok(vec![self.0])
    }
}
#[test]
fn reference() {
    let mut vm = Instance::new(
        Clock::default(),
        Limits {
            fuel: 1_500_000_000,
            ..Default::default()
        },
    )
    .unwrap();
    let result = vm.export_run().unwrap();
    assert_eq!(result, 10.0 / 15.0);
    assert_eq!(vm.host.0, 60000);
    let hash = vm
        .rt
        .memory
        .iter()
        .fold(2166136261u32, |h, &b| (h ^ b as u32).wrapping_mul(16777619));
    assert_eq!(hash, 3423744006);
}
