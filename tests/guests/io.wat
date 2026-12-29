(module
  (import "wasi_snapshot_preview1" "fd_read" (func $read (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $write (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (import "wasi_snapshot_preview1" "args_sizes_get" (func $args (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "environ_sizes_get" (func $env (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_open" (func $open (param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\40\00\00\00\20\00\00\00")
  (data (i32.const 32) "test")
  (func $check (param i32)
    local.get 0 if local.get 0 call $exit end)
  (func $echo (param i32)
    local.get 0 i32.const 0 i32.const 1 i32.const 4 call $read call $check
    i32.const 1 i32.const 0 i32.const 1 i32.const 8 call $write call $check)
  (func (export "_start")
    i32.const 16 i32.const 20 call $args call $check
    i32.const 16 i32.load i32.const 1 i32.ne call $check
    i32.const 16 i32.const 20 call $env call $check
    i32.const 16 i32.load i32.const 1 i32.ne call $check
    i32.const 0 call $echo
    i32.const 0 call $exit unreachable)
  (func (export "mount")
    i32.const 3 i32.const 0 i32.const 32 i32.const 4 i32.const 0
    i64.const 2 i64.const 0 i32.const 0 i32.const 24 call $open call $check
    i32.const 24 i32.load call $echo))
