// Standalone Rust guest fixture, compiled for wasm32-unknown-unknown.
// All foreign calls are WASI Preview 1 imports into the generated sandbox.
#![no_std]

#[repr(C)]
struct IoVec {
    bytes: *mut u8,
    len: usize,
}

#[link(wasm_import_module = "wasi_snapshot_preview1")]
unsafe extern "C" {
    fn fd_read(fd: u32, iov: &IoVec, count: u32, n: &mut usize) -> u32;
    fn fd_write(fd: u32, iov: &IoVec, count: u32, n: &mut usize) -> u32;
    fn proc_exit(status: u32) -> !;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

#[unsafe(no_mangle)]
pub extern "C" fn _start() {
    let mut buf = [0; 256];
    let mut n = 0;
    loop {
        let mut io = IoVec {
            bytes: buf.as_mut_ptr(),
            len: buf.len(),
        };
        // SAFETY: io describes the live buffer and n is a disjoint result slot.
        let status = unsafe { fd_read(0, &io, 1, &mut n) };
        if status != 0 {
            // SAFETY: the exit import takes only an integer status.
            unsafe { proc_exit(status) }
        }
        if n == 0 {
            return;
        }
        buf[..n].make_ascii_uppercase();
        io.len = n;
        // SAFETY: use a fresh pointer after the mutable borrow above.
        io.bytes = buf.as_mut_ptr();
        let status = unsafe { fd_write(1, &io, 1, &mut n) };
        if status != 0 || n != io.len {
            // SAFETY: the exit import takes only an integer status.
            unsafe { proc_exit(1) }
        }
    }
}
