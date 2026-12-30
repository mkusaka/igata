(module
  (type $returns_i64 (func (param i32) (result i64)))
  (type $takes_i64 (func (param i32 i64) (result i32)))
  (import "env" "invoke_ji" (func $invoke_ji (param i32 i32) (result i32)))
  (import "env" "invoke_iij" (func $invoke_iij (param i32 i32 i32 i32) (result i32)))
  (export "run_ji" (func $invoke_ji))
  (export "run_iij" (func $invoke_iij))
  (table 7 funcref)
  (global $high (mut i32) (i32.const 0))
  (elem (i32.const 0) $return_first $return_second $take_first $take_second $wrong $trap)

  (func $return_first (type $returns_i64)
    i64.const 0x9234567800000000
    local.get 0 i64.extend_i32_u i64.or)
  (func $return_second (type $returns_i64)
    i64.const 0x1234567800000000
    local.get 0 i64.extend_i32_u i64.or)
  (func $take_first (type $takes_i64)
    local.get 0 local.get 1 i32.wrap_i64 i32.add
    local.get 1 i64.const 32 i64.shr_u i32.wrap_i64 i32.xor)
  (func $take_second (type $takes_i64)
    local.get 1 i64.const 32 i64.shr_u i32.wrap_i64)
  (func $wrong (result i32) i32.const 77)
  (func $trap (type $returns_i64) unreachable)

  (func (export "dynCall_ji") (param $slot i32) (param $arg i32) (result i32)
    (local $result i64)
    local.get $arg local.get $slot call_indirect (type $returns_i64)
    local.tee $result i64.const 32 i64.shr_u i32.wrap_i64 global.set $high
    local.get $result i32.wrap_i64)
  (func (export "dynCall_iij") (param $slot i32) (param $arg i32)
                            (param $low i32) (param $high_bits i32) (result i32)
    local.get $arg
    local.get $low i64.extend_i32_u
    local.get $high_bits i64.extend_i32_u i64.const 32 i64.shl i64.or
    local.get $slot call_indirect (type $takes_i64))

  (func (export "read_high") (result i32) global.get $high)
  (func (export "swap")
    i32.const 0 ref.func $return_second table.set
    i32.const 2 ref.func $take_second table.set))
