use igata_abi::{Instance, Limits, bindings::*};
fn main() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    let _ = call_call_callback(&mut guest, GuestFnI32::from_slot(1), 41);
}
