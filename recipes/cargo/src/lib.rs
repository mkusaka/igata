#![no_std]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

#[unsafe(no_mangle)]
pub extern "C" fn blend(a: u32, b: u32) -> u32 {
    a.rotate_left(7).wrapping_add(b)
}
