(module
  ;; Finite positive trip count; dynamic wrapping add is loop-carried.
  (func (export "add_chain") (param $seed i32) (param $n i32) (result i32)
    (loop $again
      local.get $seed
      local.get $n
      i32.add
      i32.const 5
      i32.rotl
      local.set $seed
      local.get $n
      i32.const 1
      i32.sub
      local.tee $n
      br_if $again)
    local.get $seed))
