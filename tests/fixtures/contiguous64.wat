(module
  (memory i64 1)
  (func (export "copy") (param $d i64) (param $s i64) (param $n i32) (param $unit i32) (result i64)
    loop $again
      local.get $d local.get $s i32.load offset=1 i32.store offset=2
      local.get $s i64.const 4 i64.add local.set $s
      local.get $d i64.const 4 i64.add local.set $d
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end local.get $d)
  (func (export "fill") (param $d i64) (param $byte i32) (param $n i32) (param $unit i32) (result i64)
    loop $again
      local.get $d local.get $byte i32.store8
      local.get $d i64.const 1 i64.add local.set $d
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end local.get $d)
  (func (export "sum") (param $acc i32) (param $p i64) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $acc local.get $p i32.load i32.add local.set $acc
      local.get $p i64.const 4 i64.add local.set $p
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end local.get $acc))
