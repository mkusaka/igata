(module
  (type $zero (func (result i32)))
  (type $one (func (param i32) (result i32)))
  (type $wide (func (param i64) (result i64)))
  (import "env" "table" (table 1 1 funcref))
  (func $probe (export "probe") (result i32) i32.const 3)
  (func (export "legacy") (param i32) (result i32) local.get 0 call_indirect (type $zero))
)
