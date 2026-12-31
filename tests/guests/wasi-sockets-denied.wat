(module
  (import "wasi_snapshot_preview1" "sock_accept" (func $accept (param i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "sock_recv" (func $recv (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "sock_send" (func $send (param i32 i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "sock_shutdown" (func $shutdown (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (func $check (param i32)
    local.get 0 i32.const 76 i32.ne if unreachable end
    i32.const 64 i32.load i32.const 1515870810 i32.ne if unreachable end)
  (func (export "_start")
    i32.const 64 i32.const 1515870810 i32.store
    i32.const 0 i32.const 0 i32.const 64 call $accept call $check
    i32.const 0 i32.const 64 i32.const 1 i32.const 0 i32.const 64 i32.const 64 call $recv call $check
    i32.const 0 i32.const 64 i32.const 1 i32.const 0 i32.const 64 call $send call $check
    i32.const 0 i32.const 0 call $shutdown call $check))
