# Host callbacks in function tables

Generated Rust instances expose `install_table_callback` for eligible core
modules with a private, 32-bit `funcref` table zero. The host supplies a slot,
the module and function names passed to its `Host` implementation, and a
`TableCallbackType`.

| Callback type | Wasm signature |
| --- | --- |
| `I32` | `() -> i32` |
| `I32ToI32` | `(i32) -> i32` |

Install after constructing the instance and growing the table if needed.
The slot must already exist and contain null. The guest must declare an
unambiguous type for the chosen signature. Installation calls
`Host::validate_import`. Execution uses the usual typed indirect-call,
host-call, and fuel checks.

For `--forward-invoke invoke_i` and `--forward-invoke invoke_ii`, a
matching declared type can supply the target signature even if only the
host implements it. The table slot still needs a compatible callback or
guest function at the time of the call.

Checkpoints carry the table entries and callback definitions together. A
fork can retain a callback after another branch restores an older
checkpoint. New installations receive fresh references, so discarded
references cannot select a replacement callback.
The runtime retains callback definitions for references still held by the
guest and bounds the number of definitions with `Limits::max_table`.

This API is for standalone core guests. Modules with shared tables,
dynamic function definitions, component bindings, or C bindings use their
existing mechanisms.
