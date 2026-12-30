(component
  (type $stream (stream u64))
  (core module $mem (memory (export "mem") 64))
  (core instance $m (instantiate $mem))
  (alias core export $m "mem" (core memory $mem))
  (core func $new (canon stream.new $stream))
  (core func $read (canon stream.read $stream async (memory $mem)))
  (core func $write (canon stream.write $stream async (memory $mem)))
  (core func $load (canon stream.read $stream async gc))
  (core func $store (canon stream.write $stream async gc))
  (core module $app
    (type $in (array i64))
    (type $out (array (mut i64)))
    (import "" "memory" (memory 64))
    (import "" "new" (func $new (result i64)))
    (import "" "read" (func $read (param i32 i32 i32) (result i32)))
    (import "" "write" (func $write (param i32 i32 i32) (result i32)))
    (import "" "load" (func $load (param i32 (ref $out) i32 i32) (result i32)))
    (import "" "store" (func $store (param i32 (ref $in) i32 i32) (result i32)))
    (func $writer (param i64) (result i32)
      local.get 0 i64.const 32 i64.shr_u i32.wrap_i64)
    ;; Read the first half into GC storage and the rest into linear memory.
    ;; An oversized second request must stop exactly at the end of the queue.
    (func (export "feed") (param $id i32) (param $n i32) (result i64)
      (local $dst (ref $out))
      local.get $id local.get $n i32.const 1 i32.add array.new_default $out
      local.tee $dst i32.const 1 local.get $n call $load
      local.get $n i32.const 4 i32.shl i32.ne if unreachable end
      local.get $id i32.const 16 local.get $n i32.const 8 i32.add call $read
      local.get $n i32.const 4 i32.shl i32.ne if unreachable end
      local.get $id i32.const 16 i32.const 1 call $read i32.const 1 i32.ne if unreachable end
      local.get $dst local.get $n array.get $out i32.const 16 i64.load i64.xor)
    (func (export "copy") (param $src (ref $in)) (result (ref $out))
      (local $n i32) (local $pair i64) (local $dst (ref $out))
      local.get $src array.len i32.const 2 i32.sub local.set $n
      call $new local.tee $pair call $writer local.get $src i32.const 1 local.get $n
      call $store i32.const -1 i32.ne if unreachable end
      local.get $pair i32.wrap_i64 i32.const 16 local.get $n call $read
      local.get $n i32.const 4 i32.shl i32.ne if unreachable end
      call $new local.tee $pair i32.wrap_i64
      local.get $n i32.const 3 i32.add array.new_default $out local.tee $dst
      i32.const 2 local.get $n call $load i32.const -1 i32.ne if unreachable end
      local.get $pair call $writer i32.const 16 local.get $n call $write
      local.get $n i32.const 4 i32.shl i32.ne if unreachable end
      local.get $dst))
  (core instance $i (instantiate $app (with "" (instance
    (export "memory" (memory $mem))
    (export "new" (func $new)) (export "read" (func $read)) (export "write" (func $write))
    (export "load" (func $load)) (export "store" (func $store))))))
  (func (export "feed") (param "items" $stream) (param "n" u32) (result u64)
    (canon lift (core func $i "feed") gc))
  (func (export "copy") (param "values" (list u64)) (result (list u64))
    (canon lift (core func $i "copy") gc)))
