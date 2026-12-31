use igata_abi::bindings::GuestFnI32ToI32;
fn main() {
    let slot = GuestFnI32ToI32::from_slot(1);
    let _ = slot.bytes(&[0u8; 4], 1);
}
