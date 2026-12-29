(module
  (func $tail (export "tail64") (param $x i64) (param $n i64) (result i64)
    local.get $n i64.eqz if local.get $x return end
    local.get $x local.get $n i64.add i64.const 13 i64.rotl
    local.get $n i64.const -1 i64.add return_call $tail)
  (func (export "scan64") (param $x i64) (param $n i64) (result i64)
    block $done
      loop $again
        local.get $n i64.eqz br_if $done
        local.get $x local.get $n i64.add i64.const 13 i64.rotl local.set $x
        local.get $n i64.const 1 i64.sub local.set $n
        br $again
      end
    end local.get $x))
