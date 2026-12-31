(module
  (import "wasi_snapshot_preview1" "fd_renumber" (func $fd_renumber (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_filestat_set_times" (func $fd_filestat_set_times (param i32 i64 i64 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_filestat_set_times" (func $path_filestat_set_times (param i32 i32 i32 i32 i64 i64 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_link" (func $path_link (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_readlink" (func $path_readlink (param i32 i32 i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "path_symlink" (func $path_symlink (param i32 i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\5a\5a\5a\5a")
  (data (i32.const 65535) "\5a")
  (func (export "_start")
    i32.const -1 i32.const -1 call $fd_renumber i32.const 52 i32.ne if unreachable end
    i32.const -1 i64.const -1 i64.const -1 i32.const -1 call $fd_filestat_set_times i32.const 52 i32.ne if unreachable end
    i32.const -1 i32.const -1 i32.const -1 i32.const -1 i64.const -1 i64.const -1 i32.const -1 call $path_filestat_set_times i32.const 52 i32.ne if unreachable end
    i32.const -1 i32.const -1 i32.const -1 i32.const -1 i32.const -1 i32.const -1 i32.const -1 call $path_link i32.const 52 i32.ne if unreachable end
    i32.const -1 i32.const -1 i32.const -1 i32.const -1 i32.const -1 i32.const -1 call $path_readlink i32.const 52 i32.ne if unreachable end
    i32.const -1 i32.const -1 i32.const -1 i32.const -1 i32.const -1 call $path_symlink i32.const 52 i32.ne if unreachable end
    i32.const 0 i32.load i32.const 1515870810 i32.ne if unreachable end
    i32.const 65535 i32.load8_u i32.const 90 i32.ne if unreachable end
  ))
