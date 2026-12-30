(component
  (core func $get (canon context.get i32 0))
  (core func $set (canon context.set i32 0))
  (core instance $context (export "get" (func $get)) (export "set" (func $set)))
  (core module $m
    (import "context" "get" (func $get (result i32)))
    (import "context" "set" (func $set (param i32)))
    (func (export "write") (param i32) (result i32) (local i32)
      loop $next
        local.get 1 i32.const 1 i32.add local.tee 1 call $set
        local.get 1 local.get 0 i32.lt_u br_if $next
      end
      call $get)
    (func (export "increment") (param i32) (result i32)
      loop $next
        call $get i32.const 1 i32.add call $set
        local.get 0 i32.const 1 i32.sub local.tee 0 br_if $next
      end
      call $get))
  (core instance $guest (instantiate $m (with "context" (instance $context))))
  (func (export "write") (param "n" u32) (result u32)
    (canon lift (core func $guest "write")))
  (func (export "increment") (param "n" u32) (result u32)
    (canon lift (core func $guest "increment"))))
