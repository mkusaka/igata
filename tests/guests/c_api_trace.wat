(module
  (func $a (param i32) (result i32) i32.const 1 local.get 0 i32.div_s)
  (func $b (export "other") (param i32) (result i32) i32.const 1 local.get 0 i32.div_s)
  (func $middle (param i32) (result i32) local.get 0 call $a)
  (func (export "outer") (param i32) (result i32) local.get 0 call $middle)
  (func (export "tail") (param i32) (result i32) local.get 0 return_call $b)
  (tag $tag)
  (func $throw throw $tag)
  (func (export "throw") call $throw))
