# Linux experiment: v86 CPU helpers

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

## Scope and next boundary

Selecting just the helpers produced about 224 KiB of generated files.
Including CPU reset expanded that tree to about 21 MiB and called the
host's `microtick` clock in the Node probe. The smoke test uses a host
that rejects callbacks. It skips reset, instruction dispatch, dynamic
code generation, device models and hardware timers. A boot test would
also need an emulated machine configuration, firmware, kernel, root
filesystem and an observable boot milestone such as a serial console line.
