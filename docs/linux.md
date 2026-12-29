# Booting Linux on a translated RISC-V CPU

Run `bash scripts/linux-boot.sh` with a C compiler supporting freestanding
wasm32, Python 3, curl, sha256sum, Cargo and mold. Set `WASI_SDK_PATH` for
the WASI SDK's Clang or `ZIG` for the Zig executable. The fallback uses
`clang` on PATH. For example, with Zig installed:

```sh
RUSTUP_TOOLCHAIN=ohm ZIG=zig bash scripts/linux-boot.sh
```

The script downloads the [mini-rv32ima CPU and device tree](https://github.com/cnlohr/mini-rv32ima/tree/84858f58cb41899705e2ff2d6ee3b2d5c0795bfe/mini-rv32ima)
and a [Linux 6.1.14 RV32 no-MMU image](https://github.com/cnlohr/mini-rv32ima-images/tree/7da8c6e486b7d510426b5c2283cd338abcf04eb7/images).
It verifies digests before compilation and checks the compressed and
uncompressed kernel inputs separately. For offline execution, place
`mini-rv32ima.h`, `default64mbdtc.h` and the pinned archive renamed
`linux.zip` in `IGATA_WORKLOAD_DIR`. The kernel stays in a temporary
directory. Review the upstream licensing and corresponding source
requirements before redistribution.

The [freestanding C adapter](../scripts/workloads/rv32.c) supplies 64 MiB
of physical RAM, a fixed-rate timer and a buffered UART. Igata translates
the resulting import-free Wasm to Rust. The [Rust test](../scripts/workloads/rv32.rs)
loads the kernel into the emulated RAM and checks the Linux banner,
`/bin/sh` startup and a shell prompt. Only then does it deliver commands
over the UART. The shell must compute `6*7` and print `IGATA-42`, followed
by a separate `Linux` output line from `uname -s`. Matching an echoed
command alone cannot pass. No host shell, filesystem, network device or
browser is reachable by the kernel.

In a local Zig 0.13.0, Ohm and mold run, the Wasm contained six functions
and zero imports. Both V8 and the release Rust guest reached the expected
output after 257 batches of up to 131,072 emulated instructions. The Rust
test completed in 12.02 seconds in a repeat run. Rebuilding the CPU with
WASI SDK 35 also passed in 257 batches under Igata. A fixed batch limit,
fuel and a two-minute execution deadline guard regressions. This setup
boots a single-core kernel with the shell as init. It does not emulate
a full distribution's service startup or a multiprocessor machine.

## Separate x86 experiment with v86 CPU helpers

The experiment covers one dependency of an emulated x86 Linux machine.
It executes nine exports of the [v86](https://github.com/copy/v86)
WebAssembly CPU core after translation to Rust. **No Linux kernel or
operating system boots in this test.**

```sh
RUSTUP_TOOLCHAIN=ohm bash scripts/linux.sh
```

The script retrieves only the 2,047,744-byte
[v86 module](https://github.com/felixrieseberg/windows95/blob/051065e5ae815203a0a9038e01eefdf3c10519f1/src/renderer/lib/build/v86.wasm)
from a pinned downstream distribution. No firmware or disk images are
downloaded. A SHA-256 check runs before translation, including when using
an offline copy at `$IGATA_WORKLOAD_DIR/v86.wasm`. Set `IGATA_BIN` to use
an existing compiler. The temporary generated crate has no dependencies.

Both [Rust tests](../scripts/workloads/linux.rs) passed locally using Ohm
and mold. A Node WebAssembly reference run on a fresh instance gave these
16-bit results and lazy flag values before CPU reset.

| Operation | Result | EFLAGS |
| --- | --- | --- |
| 0xffff + 1 | 0 | 0x55 |
| 0 − 1 | 0xffff | 0x95 |
| 0x7fff + 1 | 0x8000 | 0x894 |

The tests also cover parity for all 256 low bytes, population counts,
bit scans and both rotations for counts 1 through 31. The zero-input scan
case checks this emulator's behavior. Real x86 leaves the destination
undefined for that case.

### Scope of the v86 experiment

Selecting just the helpers produced about 224 KiB of generated files.
Including CPU reset expanded that tree to about 21 MiB and called the
host's `microtick` clock in the Node probe. The smoke test uses a host
that rejects callbacks. It skips reset, instruction dispatch, dynamic
code generation, device models and hardware timers. A boot test would
also need an emulated machine configuration, firmware, kernel, root
filesystem and an observable boot milestone such as a serial console line.
