(module
  (import "env" "memory" (memory 1 1))
  (func (export "relocate")
    i32.const 8 i32.const 16909060 i32.store))
