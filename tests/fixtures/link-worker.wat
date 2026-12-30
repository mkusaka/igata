(component
  (core module $m (func (export "f") (result i32) i32.const 73))
  (core instance $i (instantiate $m))
  (func (export "step") (result u32) (canon lift (core func $i "f"))))
