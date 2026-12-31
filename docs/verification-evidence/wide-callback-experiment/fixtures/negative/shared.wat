(module
  (type $zero (func (result i32)))
  (type $one (func (param i32) (result i32)))
  (type $wide (func (param i64) (result i64)))
  (table shared 1 1 (ref null (shared func)))
  (func $probe (export "probe") (result i32) i32.const 3)
)
