(module
  (func (export "gcd") (param $a i32) (param $b i32) (result i32)
    (block $done
      (loop $next
        (br_if $done (i32.eqz (local.get $b)))
        local.get $b
        local.get $a
        local.get $b
        i32.rem_u
        local.set $b
        local.set $a
        br $next))
    local.get $a))
