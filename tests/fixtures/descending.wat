(module
  (memory 1)
  (func (export "copy") (param $d i32) (param $s i32) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $d local.get $s i32.load offset=1 i32.store offset=2
      local.get $s i32.const 4 i32.sub local.set $s
      local.get $d i32.const 4 i32.sub local.set $d
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end local.get $d)
  (func (export "fill") (param $d i32) (param $byte i32) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $d local.get $byte i32.store8
      local.get $d i32.const 1 i32.sub local.set $d
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end local.get $d)
  (func (export "sum") (param $acc i32) (param $p i32) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $acc local.get $p i32.load i32.add local.set $acc
      local.get $p i32.const 4 i32.sub local.set $p
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end local.get $acc)
  (func (export "scalar-copy") (param $d i32) (param $s i32) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $d local.get $s i32.load offset=1 i32.store offset=2
      local.get $s i32.const 4 i32.sub local.set $s
      local.get $d i32.const 4 i32.sub local.set $d
      local.get $n local.get $unit i32.sub local.tee $n br_if $again
    end local.get $d)
  (func (export "scalar-fill") (param $d i32) (param $byte i32) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $d local.get $byte i32.store8
      local.get $d i32.const 1 i32.sub local.set $d
      local.get $n local.get $unit i32.sub local.tee $n br_if $again
    end local.get $d)
  (func (export "scalar-sum") (param $acc i32) (param $p i32) (param $n i32) (param $unit i32) (result i32)
    loop $again
      local.get $acc local.get $p i32.load i32.add local.set $acc
      local.get $p i32.const 4 i32.sub local.set $p
      local.get $n local.get $unit i32.sub local.tee $n br_if $again
    end local.get $acc))
