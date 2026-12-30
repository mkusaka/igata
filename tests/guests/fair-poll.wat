(component
  (core module $heap (memory (export "memory") 1))
  (core instance $h (instantiate $heap))
  (alias core export $h "memory" (core memory $mem))
  (type $s (stream u32))
  (core func $pair (canon stream.new $s))
  (core func $read (canon stream.read $s async (memory $mem)))
  (core func $write (canon stream.write $s async (memory $mem)))
  (core func $set (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $poll (canon waitable-set.poll (memory $mem)))
  (core instance $ops
    (export "mem" (memory $mem))
    (export "pair" (func $pair)) (export "set" (func $set))
    (export "read" (func $read)) (export "write" (func $write))
    (export "join" (func $join)) (export "poll" (func $poll)))
  (core module $app
    (import "" "mem" (memory 1))
    (import "" "pair" (func $pair (result i64)))
    (import "" "read" (func $read (param i32 i32 i32) (result i32)))
    (import "" "write" (func $write (param i32 i32 i32) (result i32)))
    (import "" "set" (func $set (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "poll" (func $poll (param i32 i32) (result i32)))
    (func $arm (param $p i32)
      local.get $p i32.load i32.const 8 i32.const 1 call $read
      i32.const -1 i32.ne if unreachable end
      local.get $p i32.load offset=4 i32.const 12 i32.const 1 call $write
      i32.const 16 i32.ne if unreachable end)
    (func $prepare (param $p i32) (param $set i32)
      local.get $p call $pair i64.store
      local.get $p call $arm
      local.get $p i32.load local.get $set call $join)
    (func $consume (param $p i32) (param $set i32)
      local.get $set i32.const 0 call $poll i32.const 2 i32.ne if unreachable end
      i32.const 0 i32.load local.get $p i32.load i32.ne if unreachable end
      i32.const 4 i32.load i32.const 16 i32.ne if unreachable end
      local.get $p call $arm)
    (func (export "run") (param $count i32)
      (local $a i32) (local $b i32) (local $p i32) (local $end i32) (local $round i32)
      call $set local.set $a
      call $set local.set $b
      local.get $count i32.const 8 i32.mul i32.const 32 i32.add local.set $end
      i32.const 32 local.set $p
      loop $allocate
        local.get $p local.get $a call $prepare
        local.get $p i32.const 8 i32.add local.tee $p local.get $end i32.lt_u br_if $allocate
      end
      i32.const 16 local.get $b call $prepare
      i32.const 3 local.set $round
      loop $rounds
        i32.const 32 local.set $p
        loop $each
          local.get $p local.get $a call $consume
          i32.const 16 local.get $b call $consume
          local.get $p i32.const 8 i32.add local.tee $p local.get $end i32.lt_u br_if $each
        end
        local.get $round i32.const 1 i32.sub local.tee $round br_if $rounds
      end))
  (core instance $i (instantiate $app (with "" (instance $ops))))
  (func (export "run") (param "count" u32) (canon lift (core func $i "run"))))
