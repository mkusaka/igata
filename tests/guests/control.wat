(module
  (type $sig (func (param i32) (result i32)))
  (memory 1 2)
  (table 4 funcref)
  (data (i32.const 0) "abc")
  (data $bytes "def")
  (elem (i32.const 0) $inc $pair)
  (global $seed (mut i32) (i32.const 0))
  (start $start)
  (func $start i32.const 5 global.set $seed)
  (func $inc (type $sig) local.get 0 global.get $seed i32.add)
  (func $pair (export "pair") (param i32) (result i32 i32)
    local.get 0 local.get 0 call $inc)
  (func (export "indirect") (param i32) (result i32)
    i32.const 7 local.get 0 call_indirect (type $sig))
  (func (export "branch") (param i32) (result i32 i32)
    i32.const 99
    i32.const 2 i32.const 3 local.get 0 br_if 0
    drop drop drop i32.const 4 i32.const 5)
  (func (export "bulk")
    i32.const 3 i32.const 0 i32.const 3 memory.init $bytes data.drop $bytes)
  (func $recur (export "recur") (param i32) (result i32)
    local.get 0 if (result i32)
      local.get 0 i32.const 1 i32.sub call $recur i32.const 1 i32.add
    else i32.const 0 end)
  (func $tail (export "tail") (param i32) (result i32)
    local.get 0 if
      local.get 0 i32.const 1 i32.sub return_call $tail
    end i32.const 42)
  (func (export "bad") (result i32) i32.const -1 i32.load)
  (func (export "spin") loop br 0 end))
