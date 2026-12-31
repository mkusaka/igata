(module
  (type $zero (func (result i32)))
  (type $one (func (param i32) (result i32)))
  (type $wide1 (sub (func (param i64) (result i64))))
  (type $wide2 (sub final (func (param i64) (result i64))))
  (table 1 1 funcref)
  (func $probe (export "probe") (result i32) i32.const 3)
  (func (export "legacy") (param i32) (result i32) local.get 0 call_indirect (type $zero))
)
