(module
  (import "env" "mem" (memory $a 1 3))
  (import "env" "touch" (func $touch))
  (import "env" "alias" (memory $b 1 3))
  (import "env" "shared" (memory $shared 1 2 shared))
  (export "mem" (memory $a))
  (export "alias" (memory $b))
  (export "shared" (memory $shared))
  (data (memory $b) (i32.const 4) "\29")
  (func $init
    i32.const 0 i32.const 4 i32.load $a i32.store $a
    call $touch)
  (start $init)
  (func (export "read") (result i32) i32.const 0 i32.load $b)
  (func (export "grow") (result i32) i32.const 1 memory.grow $b)
  (func (export "move")
    i32.const 1 i32.const 0 i32.const 4 memory.copy $b $a
    i32.const 0 i32.const 1 i32.const 4 memory.copy $shared $a)
  (func (export "wait") (result i32)
    i32.const 0 i32.const 0 i64.const 0 memory.atomic.wait32 $a))
