(component
  (type $short (flags "a" "b" "c"))
  (export $s "small" (type $short))
  (type $wide (flags "a" "b" "c" "d" "e" "f" "g" "h" "i" "j" "k" "l" "m" "n" "o" "p" "q"))
  (export $l "large" (type $wide))
  (type $small (future $s))
  (core func $small-new (canon future.new $small))
  (core func $small-write (canon future.write $small async gc))
  (type $large (future $l))
  (core func $large-new (canon future.new $large))
  (core func $large-write (canon future.write $large async gc))
  (type $boolean (future bool))
  (core func $boolean-new (canon future.new $boolean))
  (core func $boolean-write (canon future.write $boolean async gc))
  (type $unit (future))
  (core func $unit-new (canon future.new $unit))
  (core func $unit-write (canon future.write $unit async gc))
  (core instance $env
    (export "small-new" (func $small-new)) (export "small-write" (func $small-write))
    (export "large-new" (func $large-new)) (export "large-write" (func $large-write))
    (export "boolean-new" (func $boolean-new)) (export "boolean-write" (func $boolean-write))
    (export "unit-new" (func $unit-new)) (export "unit-write" (func $unit-write))
  )
  (core module $m
    (import "" "small-new" (func $small-new (result i64)))
    (import "" "small-write" (func $small-write (param i32 i32) (result i32)))
    (import "" "large-new" (func $large-new (result i64)))
    (import "" "large-write" (func $large-write (param i32 i32) (result i32)))
    (import "" "boolean-new" (func $boolean-new (result i64)))
    (import "" "boolean-write" (func $boolean-write (param i32 i32) (result i32)))
    (import "" "unit-new" (func $unit-new (result i64)))
    (import "" "unit-write" (func $unit-write (param i32) (result i32)))
    (func (export "small") (param i32) (result i32) (local i64)
      call $small-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64
      local.get 0 call $small-write i32.const -1 i32.ne if unreachable end
      local.get 1 i32.wrap_i64)
    (func (export "large") (param i32) (result i32) (local i64)
      call $large-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64
      local.get 0 call $large-write i32.const -1 i32.ne if unreachable end
      local.get 1 i32.wrap_i64)
    (func (export "boolean") (param i32) (result i32) (local i64)
      call $boolean-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64
      local.get 0 call $boolean-write i32.const -1 i32.ne if unreachable end
      local.get 1 i32.wrap_i64)
    (func (export "unit") (param i32) (result i32) (local i64)
      call $unit-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64
      call $unit-write i32.const -1 i32.ne if unreachable end
      local.get 1 i32.wrap_i64)
  )
  (core instance $i (instantiate $m (with "" (instance $env))))
  (func (export "send-small") (param "value" u32) (result $small) (canon lift (core func $i "small") gc))
  (func (export "send-large") (param "value" u32) (result $large) (canon lift (core func $i "large") gc))
  (func (export "send-boolean") (param "value" u32) (result $boolean) (canon lift (core func $i "boolean") gc))
  (func (export "send-unit") (param "value" u32) (result $unit) (canon lift (core func $i "unit") gc))
)
