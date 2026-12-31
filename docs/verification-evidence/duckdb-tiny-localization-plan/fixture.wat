(module
  (type $ret_i32 (func (result i32)))
  (import "env" "memory" (memory 1 1))
  (import "env" "__indirect_function_table" (table 1 2 funcref))
  (import "env" "__memory_base" (global i32))
  (import "env" "_embind_register_integer" (func $integer (param i32 i32 i32 i32 i32)))
  (import "env" "_emscripten_get_progname" (func $program (param i32 i32)))
  (import "env" "unimplemented" (func $unknown))
  (import "wasi_snapshot_preview1" "environ_sizes_get" (func $sizes (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "environ_get" (func $env (param i32 i32) (result i32)))
  (data (i32.const 16) "int\00")
  (func $slot_target (export "slot_target") (type $ret_i32)
    global.get 0)
  (func (export "slot_call") (result i32)
    i32.const 1 call_indirect (type $ret_i32))
  (func (export "relocate")
    i32.const 8 i32.const 16909060 i32.store)
  (func (export "initialize") (result i32)
    i32.const 1 i32.const 16 i32.const 4 i32.const 0 i32.const -1 call $integer
    i32.const 32 i32.const 32 call $program
    i32.const 64 i32.const 68 call $sizes drop
    i32.const 80 i32.const 112 call $env drop
    global.get 0))
