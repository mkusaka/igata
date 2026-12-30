(component
  (import "message" (func $message (result string)))
  (core func $get (canon context.get i64 0))
  (core func $set (canon context.set i64 0))
  (core func $get1 (canon context.get i64 1))
  (core func $set1 (canon context.set i64 1))
  (core func $inc (canon backpressure.inc))
  (core func $dec (canon backpressure.dec))
  (core func $width (canon thread.available-parallelism))
  (core func $index (canon thread.index))
  (core func $yield (canon thread.yield))
  (core func $forbidden (canon waitable-set.new))
  (core instance $ops
    (export "index" (func $index)) (export "yield" (func $yield))
    (export "get" (func $get)) (export "set" (func $set))
    (export "get1" (func $get1)) (export "set1" (func $set1))
    (export "inc" (func $inc)) (export "dec" (func $dec))
    (export "width" (func $width)) (export "forbidden" (func $forbidden)))
  (core module $support
    (import "ops" "get" (func $get (result i64)))
    (import "ops" "set" (func $set (param i64)))
    (import "ops" "get1" (func $get1 (result i64)))
    (import "ops" "set1" (func $set1 (param i64)))
    (import "ops" "inc" (func $inc))
    (import "ops" "dec" (func $dec))
    (import "ops" "width" (func $width (result i32)))
    (import "ops" "forbidden" (func $forbidden (result i32)))
    (import "ops" "index" (func $index (result i32)))
    (import "ops" "yield" (func $yield (result i32)))
    (memory (export "memory") 1)
    (global $last (mut i32) i32.const 0)
    (func $check-thread
      call $index global.get $last i32.eq if unreachable end
      call $index global.set $last
      call $yield drop
      call $index global.get $last i32.ne if unreachable end)
    (global $calls (mut i32) i32.const 0)
    (func $fresh
      call $get call $get1 i64.or i64.eqz if else unreachable end
      i64.const -1 call $set
      i64.const 0x100000001 call $set1
      call $get i64.const -1 i64.ne if unreachable end
      call $get1 i64.const 0x100000001 i64.ne if unreachable end)
    (func $start call $check-thread call $fresh)
    (start $start)
    (func (export "allocate") (param i32 i32 i32 i32) (result i32)
      call $fresh
      call $inc call $dec
      call $width i32.eqz if unreachable end
      global.get $calls i32.const 1 i32.add global.set $calls
      i32.const 128)
    (func (export "bad-allocate") (param i32 i32 i32 i32) (result i32)
      call $fresh call $forbidden)
    (func (export "dtor") (param i32) call $check-thread call $fresh)
    (func (export "calls") (result i32) global.get $calls))
  (core instance $support (instantiate $support (with "ops" (instance $ops))))
  (alias core export $support "memory" (core memory $memory))
  (alias core export $support "allocate" (core func $alloc))
  (alias core export $support "bad-allocate" (core func $bad))
  (alias core export $support "dtor" (core func $dtor))
  (type $item (resource (rep i32) (dtor (core func $dtor))))
  (core func $new (canon resource.new $item))
  (core func $rep (canon resource.rep $item))
  (core func $drop (canon resource.drop $item))
  (core func $message (canon lower (func $message) (memory $memory) (realloc $alloc)))
  (core instance $api
    (export "new" (func $new)) (export "rep" (func $rep))
    (export "drop" (func $drop)) (export "message" (func $message)))
  (core module $guest
    (import "api" "new" (func $new (param i32) (result i32)))
    (import "api" "rep" (func $rep (param i32) (result i32)))
    (import "api" "drop" (func $drop (param i32)))
    (import "api" "message" (func $message (param i32)))
    (import "ops" "get" (func $get (result i64)))
    (import "ops" "set" (func $set (param i64)))
    (import "ops" "get1" (func $get1 (result i64)))
    (import "ops" "set1" (func $set1 (param i64)))
    (import "ops" "forbidden" (func $forbidden (result i32)))
    (import "ops" "index" (func $index (result i32)))
    (global $saved (mut i32) i32.const 0)
    (global $posts (mut i32) i32.const 0)
    (func (export "run") (param i32 i32) (result i64)
      call $get call $get1 i64.or i64.eqz if else unreachable end
      i64.const 0x123456789abcdef0 call $set
      i64.const -2 call $set1
      i32.const 0 call $message
      call $index
      i32.const 91 call $new call $drop
      call $index i32.ne if unreachable end
      i32.const 77 call $new global.set $saved
      call $get)
    (func (export "post") (param i64)
      call $get local.get 0 i64.ne if unreachable end
      call $get1 i64.const -2 i64.ne if unreachable end
      global.get $saved call $rep i32.const 77 i32.ne if unreachable end
      i64.const 1 call $set1
      global.get $posts i32.const 1 i32.add global.set $posts)
    (func (export "cleanup") (result i32)
      global.get $saved call $drop global.get $posts)
    (func (export "noop"))
    (func (export "bad-post") call $forbidden drop))
  (core instance $i (instantiate $guest (with "ops" (instance $ops)) (with "api" (instance $api))))
  (alias core export $i "post" (core func $post))
  (alias core export $i "bad-post" (core func $bad-post))
  (func (export "run") (param "input" string) (result u64)
    (canon lift (core func $i "run") (memory $memory) (realloc $alloc) (post-return $post)))
  (func (export "bad-alloc") (param "input" string) (result u64)
    (canon lift (core func $i "run") (memory $memory) (realloc $bad)))
  (func (export "bad-post") (canon lift (core func $i "noop") (post-return $bad-post)))
  (func (export "calls") (result u32) (canon lift (core func $support "calls")))
  (func (export "cleanup") (result u32) (canon lift (core func $i "cleanup"))))
