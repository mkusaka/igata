use igata_abi::{Instance, Limits, bindings::*};
fn main() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    let _ = call_call_callback(&mut guest, GuestPtr(1), 41);
}
