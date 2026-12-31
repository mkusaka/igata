(module
  (import "env" "memory" (memory 1 1))
  (import "env" "__memory_base" (global i32))
  (import "env" "_embind_register_integer" (func $integer (param i32 i32 i32 i32 i32)))
  (data (i32.const 16) "int\00")
  (func (export "initialize") (result i32)
    i32.const 1 i32.const 16 i32.const 4 i32.const 0 i32.const -1 call $integer
    global.get 0))
