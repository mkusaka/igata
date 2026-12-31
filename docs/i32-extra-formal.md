# Remaining i32 actual-artifact verification

The actual generated module now has seven additional nontrapping i32
operators: subtraction, or, xor, rotate-right, shift-left, unsigned
shift-right and signed shift-right. Four use leaf dispatch and three
use explicit two-state dispatcher loops. The proof runner generates all
seven functions in one ordinary guest, checks the complete export,
FUNC, typed export wrapper, dispatcher, and leaf mapping, and verifies
the literal emitted Rust with ghost-only augmentation (checked by
erasure). It imports the independently verified integer Wasm source
semantics from the typed-control proof export.

Verus 0.2026.12.27.fb52791 with Rust 1.100.1 completed 44 verified
obligations (5,6,6,6,6,6,9), no errors. Fourteen intentionally wrong
result/fuel variants each failed exactly one expected proof function,
with the corresponding diagnostic category and obligation marker. The
proof includes arbitrary raw u64 slots decoded as i32, exact result
and scratch slots, unchanged memory/globals/hi slots, and deterministic
fuel exhaustion and success transitions. The low-32-bit raw slot
projection and masked shift counts are explicit. Two earlier runs
that did not meet the strict proof gate are recorded but not counted.

The separate ordinary Cargo consumer runs 21,504 cases, 3,072 per
operator, including raw inputs with nonzero upper bits and normal
native typed export methods, every fuel value from 0 to 5, and exact
memory/global/high-global preservation. All passed; the normal Cargo
dependency tree remains exactly the consumer and the generated guest.
The actual generated part, runtime, public library, and manifest
hashes match the proof artifact before and after ordinary execution.

Reproduce with an independently verified typed-control proof export:
```sh
python3 verification/verify_i32_extra.py \
  --igata-bin <ordinary-compiler> --source-proof <typed-control-output> \
  --verus <pinned-verus> --output <fresh-output>
python3 verification/check_ordinary_i32_extra.py <fresh-output>
```

See `verification/i32-extra-evidence.json` for the exact source,
binary, proof candidate, diagnostic, receipt, and ordinary-run hashes.
This is a per-generated-artifact proof, not compiler-wide correctness.
The deterministic runtime tick tail is within the proof projection;
native polling, cancellation/deadline, linker and full native Instance
refinement remain open. The earlier four i32 artifacts and the
separate trapping arithmetic artifacts have their own evidence.
