(component
  (type $s (stream u8))
  (core module $heap
    (memory (export "a") 5)
    (memory (export "b") i64 4))
  (core instance $h (instantiate $heap))
  (alias core export $h "a" (core memory $a))
  (alias core export $h "b" (core memory $b))
  (core func $new (canon stream.new $s))
  (core func $ra (canon stream.read $s async (memory $a)))
  (core func $rb (canon stream.read $s async (memory $b)))
  (core func $wa (canon stream.write $s async (memory $a)))
  (core func $wb (canon stream.write $s async (memory $b)))
  (core func $dr (canon stream.drop-readable $s))
  (core func $dw (canon stream.drop-writable $s))
  (core func $set (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $poll (canon waitable-set.poll (memory $a)))
  (core func $drop (canon waitable-set.drop))
  (core instance $ops
    (export "new" (func $new)) (export "set" (func $set))
    (export "ra" (func $ra)) (export "rb" (func $rb))
    (export "wa" (func $wa)) (export "wb" (func $wb))
    (export "dr" (func $dr)) (export "dw" (func $dw))
    (export "join" (func $join)) (export "poll" (func $poll))
    (export "drop" (func $drop)))
  (core module $app
    (import "h" "a" (memory $a 5))
    (import "h" "b" (memory $b i64 4))
    (import "" "new" (func $new (result i64)))
    (import "" "set" (func $set (result i32)))
    (import "" "ra" (func $ra (param i32 i32 i32) (result i32)))
    (import "" "rb" (func $rb (param i32 i64 i64) (result i64)))
    (import "" "wa" (func $wa (param i32 i32 i32) (result i32)))
    (import "" "wb" (func $wb (param i32 i64 i64) (result i64)))
    (import "" "dr" (func $dr (param i32)))
    (import "" "dw" (func $dw (param i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "poll" (func $poll (param i32 i32) (result i32)))
    (import "" "drop" (func $drop (param i32)))
    (func $check (param $set i32) (param $status i32)
      local.get $set i32.const 262144 call $poll i32.const 2 i32.ne if unreachable end
      i32.const 262148 i32.load local.get $status i32.ne if unreachable end)
    (func (export "run") (param $n i32) (param $rounds i32) (result i32)
      (local $pair i64) (local $r i32) (local $w i32) (local $s i32) (local $status i32)
      call $new local.tee $pair i32.wrap_i64 local.set $r
      local.get $pair i64.const 32 i64.shr_u i32.wrap_i64 local.set $w
      local.get $r call $set local.tee $s call $join
      local.get $n i32.const 4 i32.shl local.set $status
      i32.const 0 i32.const 91 local.get $n memory.fill $a
      loop $again
        local.get $r i64.const 0 local.get $n i64.extend_i32_u call $rb
        i64.const 0xffffffff i64.ne if unreachable end
        local.get $w i32.const 0 local.get $n call $wa local.get $status i32.ne if unreachable end
        local.get $s local.get $status call $check
        local.get $n i32.const 1 i32.sub i32.const 0 i32.store8 $a
        local.get $r i32.const 0 local.get $n call $ra i32.const -1 i32.ne if unreachable end
        local.get $w i64.const 0 local.get $n i64.extend_i32_u call $wb
        local.get $status i64.extend_i32_u i64.ne if unreachable end
        local.get $s local.get $status call $check
        local.get $rounds i32.const 1 i32.sub local.tee $rounds br_if $again
      end
      local.get $r call $dr local.get $w call $dw local.get $s call $drop
      local.get $n i32.const 1 i32.sub i32.load8_u $a))
  (core instance $i (instantiate $app (with "h" (instance $h)) (with "" (instance $ops))))
  (func (export "run") (param "size" u32) (param "rounds" u32) (result u32)
    (canon lift (core func $i "run"))))
