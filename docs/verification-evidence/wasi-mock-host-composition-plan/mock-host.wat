(module
  (import "wasi_snapshot_preview1" "clock_time_get" (func $clock (param i32 i64 i32) (result i32)))
  (import "wasi_snapshot_preview1" "random_get" (func $random (param i32 i32) (result i32)))
  (memory 1 1)
  (func (export "clock_probe") (result i32)
    i32.const 1
    i64.const 0
    i32.const 0
    call $clock)
  (func (export "random_probe") (result i32)
    i32.const 8
    i32.const 8
    call $random))
