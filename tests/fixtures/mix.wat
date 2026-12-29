(module
  ;; A loop-carried dependency prevents vectorization and constant folding.
  (func (export "mix") (param $seed i32) (param $n i32) (result i32)
    (loop $again
      local.get $seed
      i32.const 7
      i32.rotl
      local.get $n
      i32.xor
      i32.const 16777619
      i32.mul
      local.set $seed
      local.get $n
      i32.const 1
      i32.sub
      local.tee $n
      br_if $again)
    local.get $seed))
