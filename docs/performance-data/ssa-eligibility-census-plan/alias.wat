(module
  (func (export "alias") (param i32 i32) (result i32) (local i32)
    local.get 0 local.get 1 i32.add
    local.tee 2 local.set 0
    local.get 2 local.get 0 i32.add)
  (func (export "high") (param i64) (result i64) (local i64)
    local.get 0 i64.const -1 i64.add
    local.tee 1 local.get 0 i64.add))
