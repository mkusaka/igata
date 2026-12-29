(module
  (func $tail (export "tail") (param $x i32) (param $n i32) (result i32) (local $t i32)
    local.get $n i32.eqz if local.get $x return end
    local.get $t if unreachable end
    i32.const 1 local.set $t
    local.get $x i32.const 7 i32.rotl local.get $n i32.xor
    local.get $n i32.const 1 i32.sub return_call $tail)
  (func (export "scan") (param $x i32) (param $n i32) (result i32)
    block $done
      loop $again
        local.get $n i32.eqz br_if $done
        local.get $x i32.const 7 i32.rotl local.get $n i32.xor local.set $x
        local.get $n i32.const 1 i32.sub local.set $n
        br $again
      end
    end local.get $x)
  (func (export "arith") (param $x i32) (param $n i32) (result i32) (local $t i32)
    loop $again
      local.get $x local.get $n i32.xor i32.const 5 i32.rotl local.set $t
      local.get $t i32.const 1 i32.add local.get $x i32.lt_u
      local.get $t i32.const 7 i32.shr_u i32.add local.get $x i32.xor
      i32.const 2654435761 i32.mul local.set $x
      local.get $n i32.const -1 i32.add local.tee $n br_if $again
    end local.get $x))
