(module
  (import "math" "bias" (func $a (param i32) (result i32)))
  (import "math" "bias" (func $b (param i32) (result i32)))
  (import "lanes" "mix\00" (func $mix (param i32 v128) (result v128 i64)))
  (memory 1)
  (global $seed (mut i32) (i32.const 0))
  (func $init i32.const 30 call $a global.set $seed)
  (start $init)
  (func (export "run") (result i32) global.get $seed call $b)
  (func (export "interrupt") (result i32)
    i32.const 0
    i32.const 0 i32.load8_u i32.const 1 i32.add
    i32.store8
    global.get $seed
    return_call $b)
  (func (export "vector") (param i32 v128) (result v128 i64)
    local.get 0 local.get 1 call $mix))
