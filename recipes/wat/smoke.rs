use igata_gcd::{Instance, Limits};

#[test]
fn compare_with_host_gcd() {
    let mut vm = Instance::new((), Limits::default()).unwrap();
    for a in 0..64 {
        for b in 0..64 {
            let (mut x, mut y) = (a, b);
            while y != 0 {
                (x, y) = (y, x % y);
            }
            assert_eq!(vm.export_gcd(a, b).unwrap(), x);
        }
    }
}
