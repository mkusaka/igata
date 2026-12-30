(module
  (type $fn (func (result i32)))
  (import "env" "targets" (table $a 2 4 funcref))
  (import "env" "hook" (func $hook))
  (import "env" "alias" (table $b 2 4 funcref))
  (import "env" "objects" (table $objects 1 2 externref))
  (table $local 2 3 funcref)
  (export "a" (table $a))
  (export "b" (table $b))
  (func $first (export "first") (type $fn) i32.const 41)
  (func $second (export "second") (type $fn) i32.const 42)
  (elem (table $a) (i32.const 0) func $first $hook)
  (elem declare func $second)
  (func (export "call") (param i32) (result i32)
    local.get 0 call_indirect $b (type $fn))
  (func (export "grow") (result i32)
    ref.func $first i32.const 1 table.grow $a)
  (func (export "bulk") (result i32)
    i32.const 1 i32.const 0 i32.const 2 table.copy $b $a
    i32.const 0 i32.const 1 i32.const 2 table.copy $local $b
    i32.const 0 ref.null func i32.const 3 table.fill $a
    i32.const 0 i32.const 0 i32.const 2 table.copy $a $local
    call $hook
    i32.const 0 i32.const 0 table.get $b table.set $b
    table.size $b)
  (func (export "clear")
    i32.const 0 ref.null func table.size $b table.fill $b)
  (func (export "set") i32.const 0 ref.func $first table.set $b)
  (func (export "prepare") i32.const 1 ref.func $second table.set $a))
