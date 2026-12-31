(module
  (memory 1)
  (func (export "opaque") (param i32) (result i32)
    local.get 0 i32.const 1 i32.add local.tee 0
    i32.load local.get 0 i32.mul))
