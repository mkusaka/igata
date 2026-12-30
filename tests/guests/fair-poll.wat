(component
  (import "pending" (func $pending async))
  (core module $heap (memory (export "memory") 1))
  (core instance $h (instantiate $heap))
  (alias core export $h "memory" (core memory $mem))
  (type $s (stream u32))
  (core func $pending (canon lower (func $pending) async (memory $mem)))
  (core func $finish (canon subtask.drop))
  (core func $close (canon waitable-set.drop))
  (core func $pair (canon stream.new $s))
  (core func $read (canon stream.read $s async (memory $mem)))
  (core func $write (canon stream.write $s async (memory $mem)))
  (core func $set (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $poll (canon waitable-set.poll (memory $mem)))
  (core instance $ops
    (export "mem" (memory $mem))
    (export "pending" (func $pending))
    (export "finish" (func $finish))
    (export "close" (func $close))
    (export "pair" (func $pair)) (export "set" (func $set))
    (export "read" (func $read)) (export "write" (func $write))
    (export "join" (func $join)) (export "poll" (func $poll)))
  (core module $app
    (import "" "mem" (memory 1))
    (import "" "pending" (func $pending (result i32)))
    (import "" "finish" (func $finish (param i32)))
    (import "" "close" (func $close (param i32)))
    (import "" "pair" (func $pair (result i64)))
    (import "" "read" (func $read (param i32 i32 i32) (result i32)))
    (import "" "write" (func $write (param i32 i32 i32) (result i32)))
    (import "" "set" (func $set (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "poll" (func $poll (param i32 i32) (result i32)))
    (func (export "subtasks") (param $count i32)
      (local $set i32) (local $n i32)
      call $set local.set $set
      local.get $count local.set $n
      loop $start
        call $pending i32.const 4 i32.shr_u local.get $set call $join
        local.get $n i32.const 1 i32.sub local.tee $n br_if $start
      end
      loop $deliver
        local.get $set i32.const 0 call $poll i32.const 1 i32.ne if unreachable end
        i32.const 4 i32.load i32.const 2 i32.ne if unreachable end
        i32.const 0 i32.load call $finish
        local.get $count i32.const 1 i32.sub local.tee $count br_if $deliver
      end
      local.get $set call $close)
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
  (func (export "subtasks") (param "count" u32) (canon lift (core func $i "subtasks")))
  (func (export "run") (param "count" u32) (canon lift (core func $i "run"))))
