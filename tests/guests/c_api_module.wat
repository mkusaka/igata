(module
  (import "math" "twice" (func $twice (param i32) (result i32)))
  (import "math" "plus" (func $plus (param i32) (result i32)))
  (func (export "run") (param i32) (result i32)
    local.get 0 call $twice call $plus))
