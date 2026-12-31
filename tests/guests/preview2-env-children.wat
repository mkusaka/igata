(component
  (import "wasi:cli/environment@0.2.3" (instance $env
    (export "get-arguments" (func (result (list string))))))
  (component $reader
    (import "configured-environment" (instance $input
      (export "get-arguments" (func (result (list string))))))
    (alias export $input "get-arguments" (func $args))
    (core module $heap
      (memory (export "mem") 1)
      (global $next (mut i32) (i32.const 256))
      (func (export "top") (result i32) global.get $next)
      (func (export "realloc") (param i32 i32 i32 i32) (result i32) (local $p i32)
        global.get $next local.get 2 i32.const 1 i32.sub i32.add
        i32.const 0 local.get 2 i32.sub i32.and local.tee $p
        local.get 3 i32.add global.set $next local.get $p))
    (core instance $heap (instantiate $heap))
    (alias core export $heap "mem" (core memory $mem))
    (alias core export $heap "realloc" (core func $alloc))
    (core func $get (canon lower (func $args) (memory $mem) (realloc $alloc)))
    (core instance $env (export "args" (func $get)) (export "mem" (memory $mem)))
    (core module $capture
      (import "env" "args" (func $args (param i32)))
      (import "env" "mem" (memory 1))
      ;; The lowered list descriptor occupies bytes 16..24 in this child's memory.
      (data (i32.const 15) "\a1")
      (data (i32.const 24) "\b2")
      (func (export "capture") i32.const 16 call $args)
      (func (export "saved") (result i32) i32.const 16)
      (func (export "guards") (result i32)
        i32.const 15 i32.load8_u i32.const 161 i32.eq
        i32.const 24 i32.load8_u i32.const 178 i32.eq i32.and))
    (core instance $m (instantiate $capture (with "env" (instance $env))))
    (func (export "capture") (canon lift (core func $m "capture")))
    (func (export "saved") (result (list string))
      (canon lift (core func $m "saved") (memory $mem)))
    (func (export "heap-top") (result u32) (canon lift (core func $heap "top")))
    (func (export "guards") (result bool) (canon lift (core func $m "guards"))))
  (instance $left (instantiate $reader (with "configured-environment" (instance $env))))
  (instance $right (instantiate $reader (with "configured-environment" (instance $env))))
  (export "left" (instance $left))
  (export "right" (instance $right)))
