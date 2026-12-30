(component
  (import "pending" (func $host async))
  (import "signal" (func $signal))
  (core module $store (table (export "calls") 9 funcref) (memory (export "memory") 1))
  (core instance $s (instantiate $store))
  (alias core export $s "calls" (core table $calls))
  (alias core export $s "memory" (core memory $mem))
  (type $future (future u32))
  (core func $pair (canon future.new $future))
  (core func $read (canon future.read $future (memory $mem)))
  (core func $read-async (canon future.read $future async (memory $mem)))
  (core func $write (canon future.write $future (memory $mem)))
  (core func $drop-r (canon future.drop-readable $future))
  (core func $drop-w (canon future.drop-writable $future))
  (core func $events (canon waitable-set.wait gc))
  (core func $wait (canon waitable-set.wait (memory $mem)))
  (core func $join (canon waitable.join))
  (core func $make (canon waitable-set.new))
  (core func $close (canon waitable-set.drop))
  (core func $start (canon lower (func $host) async))
  (core func $signal (canon lower (func $signal)))
  (core func $stop (canon subtask.cancel))
  (core func $drop-task (canon subtask.drop))
  (core func $cancel-read (canon future.cancel-read $future async))
  (core type $entry (func (param i32)))
  (core type $wide (func (param i64)))
  (core func $new (canon thread.new-indirect $entry $calls))
  (core func $new64 (canon thread.new-indirect $wide $calls))
  (core func $index (canon thread.index))
  (core func $later (canon thread.resume-later))
  (core func $suspend (canon thread.suspend))
  (core func $yield (canon thread.yield))
  (core func $sr (canon thread.suspend-then-resume))
  (core func $yr (canon thread.yield-then-resume))
  (core func $sp (canon thread.suspend-then-promote))
  (core func $yp (canon thread.yield-then-promote))
  (core func $resolve (canon task.return (result u32)))
  (core func $get64 (canon context.get i64 1))
  (core func $set64 (canon context.set i64 1))
  (core func $get (canon context.get i64 0))
  (core func $set (canon context.set i64 0))
  (core instance $api
    (export "resolve" (func $resolve))
    (export "get64" (func $get64)) (export "set64" (func $set64))
    (export "start" (func $start))
    (export "signal" (func $signal))
    (export "stop" (func $stop))
    (export "drop-task" (func $drop-task))
    (export "cancel-read" (func $cancel-read))
    (export "pair" (func $pair))
    (export "read" (func $read))
    (export "read-async" (func $read-async))
    (export "write" (func $write))
    (export "drop-r" (func $drop-r))
    (export "drop-w" (func $drop-w))
    (export "events" (func $events))
    (export "wait" (func $wait))
    (export "join" (func $join))
    (export "make" (func $make))
    (export "close" (func $close))
    (export "new" (func $new)) (export "new64" (func $new64))
    (export "index" (func $index)) (export "later" (func $later))
    (export "yield" (func $yield)) (export "suspend" (func $suspend))
    (export "sr" (func $sr)) (export "yr" (func $yr))
    (export "sp" (func $sp)) (export "yp" (func $yp))
    (export "get" (func $get)) (export "set" (func $set)))
  (core module $app
    (import "s" "calls" (table 9 funcref))
    (import "a" "start" (func $start (result i32)))
    (import "a" "signal" (func $signal ))
    (import "a" "stop" (func $stop (param i32) (result i32)))
    (import "a" "drop-task" (func $drop-task (param i32)))
    (import "a" "cancel-read" (func $cancel-read (param i32) (result i32)))
    (import "s" "memory" (memory 1))
    (import "a" "pair" (func $pair (result i64)))
    (import "a" "read" (func $read (param i32 i32) (result i32)))
    (import "a" "read-async" (func $read-async (param i32 i32) (result i32)))
    (import "a" "write" (func $write (param i32 i32) (result i32)))
    (import "a" "drop-r" (func $drop-r (param i32)))
    (import "a" "drop-w" (func $drop-w (param i32)))
    (import "a" "events" (func $events (param i32) (result i32 i32 i32)))
    (import "a" "wait" (func $wait (param i32 i32) (result i32)))
    (import "a" "join" (func $join (param i32 i32)))
    (import "a" "make" (func $make (result i32)))
    (import "a" "close" (func $close (param i32)))
    (import "a" "new" (func $new (param i32 i32) (result i32)))
    (import "a" "new64" (func $new64 (param i32 i64) (result i32)))
    (import "a" "index" (func $index (result i32)))
    (import "a" "later" (func $later (param i32)))
    (import "a" "yield" (func $yield (result i32)))
    (import "a" "suspend" (func $suspend (result i32)))
    (import "a" "sr" (func $sr (param i32) (result i32)))
    (import "a" "yr" (func $yr (param i32) (result i32)))
    (import "a" "sp" (func $sp (param i32) (result i32)))
    (import "a" "yp" (func $yp (param i32) (result i32)))
    (import "a" "resolve" (func $resolve (param i32)))
    (import "a" "get64" (func $get64 (result i64)))
    (import "a" "set64" (func $set64 (param i64)))
    (import "a" "get" (func $get (result i64)))
    (import "a" "set" (func $set (param i64)))
    (global $main (mut i32) (i32.const 0))
    (global $child (mut i32) (i32.const 0))
    (global $sum (mut i32) (i32.const 0))
    (func $worker (param i32)
      call $index global.get $child i32.ne if unreachable end
      call $get i64.eqz i32.eqz if unreachable end
      call $get64 i64.eqz i32.eqz if unreachable end
      i64.const 0x123456789 call $set64
      i64.const 55 call $set
      local.get 0 global.set $sum
      global.get $main call $yr drop
      call $get64 i64.const 0x123456789 i64.ne if unreachable end
      call $get i64.const 55 i64.ne if unreachable end
      global.get $sum i32.const 1 i32.add global.set $sum)
    (func $wide (param i64) local.get 0 i64.const 32 i64.shr_u i32.wrap_i64 global.set $sum)
    (func $bad)
    (func $boom (param i32) unreachable)
    (func $nested (param i32)
      local.get 0 call $later
      call $suspend drop
      i32.const 413 global.set $sum)
    (type $body (func (param i32)))
    (type $chain (cont $body))
    (elem declare func $count)
    (func $loop (param i32)
      local.get 0 ref.func $count cont.new $chain resume $chain)
    (func $count (type $body)
      i64.const 99 call $set64
      loop
        global.get $sum i32.const 1 i32.add global.set $sum
        call $yield drop
        local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
      end)
    (func $writer (param i32)
      i32.const 40 i32.const 793 i32.store
      local.get 0 i32.const 40 call $write if unreachable end)
    (global $mode (mut i32) (i32.const 0))
    (func $interact (param i32)
      global.get $mode i32.eqz if call $signal return end
      global.get $mode i32.const 1 i32.eq if local.get 0 call $close return end
      global.get $mode i32.const 2 i32.eq if local.get 0 call $cancel-read drop return end
      local.get 0 i32.const 0 call $join)
    (elem (i32.const 0) $worker $wide $bad $boom $nested $loop $writer $interact)
    (func (export "interact") (param i32) (result i32) (local $id i32)
      local.get 0 global.set $mode
      local.get 0 i32.eqz if
        call $start i32.const 4 i32.shr_u local.set $id
        i32.const 7 local.get $id call $new call $later
        local.get $id call $stop local.get $id call $drop-task return
      end
      local.get 0 i32.const 1 i32.eq if
        call $make local.set $id
        i32.const 7 local.get $id call $new call $later
        local.get $id i32.const 48 call $wait return
      end
      call $pair i32.wrap_i64 local.set $id
      i32.const 7 local.get $id call $new call $later
      local.get $id i32.const 44 call $read)
    (func (export "channel") (param i32) (result i32)
      (local $pair i64) (local $r i32) (local $w i32) (local $set i32)
      call $pair local.tee $pair i32.wrap_i64 local.set $r
      local.get $pair i64.const 32 i64.shr_u i32.wrap_i64 local.set $w
      i32.const 6 local.get $w call $new call $later
      local.get 0 if
        local.get $r i32.const 44 call $read-async i32.const -1 i32.ne if unreachable end
        local.get $r call $make local.tee $set call $join
        local.get 0 i32.const 2 i32.eq if
          local.get $set call $events
          if unreachable end
          local.get $r i32.ne if unreachable end
          i32.const 4 i32.ne if unreachable end
        else
          local.get $set i32.const 48 call $wait i32.const 4 i32.ne if unreachable end
          i32.const 48 i32.load local.get $r i32.ne if unreachable end
        end
        local.get $r i32.const 0 call $join
        local.get $set call $close
      else
        local.get $r i32.const 44 call $read if unreachable end
      end
      local.get $r call $drop-r
      local.get $w call $drop-w
      i32.const 44 i32.load)
    (func (export "run") (param i32) (result i32)
      i64.const -3456712376912 call $set64
      i64.const 93 call $set
      call $index global.set $main
      i32.const 0 local.get 0 call $new global.set $child
      global.get $child call $sr drop
      call $get64 i64.const -3456712376912 i64.ne if unreachable end
      call $get i64.const 93 i64.ne if unreachable end
      global.get $sum local.get 0 i32.ne if unreachable end
      global.get $child call $yp drop
      global.get $sum)
    (func (export "wide") (param i64) (result i32)
      i32.const 1 local.get 0 call $new64 call $later
      call $yield drop global.get $sum)
    (func (export "nested") (result i32)
      i32.const 4 call $index call $new global.set $child
      global.get $child call $later
      global.get $child call $sp drop
      global.get $child call $yr drop global.get $sum)
    ;; The implicit thread returns before the ready worker finishes.
    ;; The callback must still see the implicit thread's context.
    (func (export "begin") (result i32)
      i64.const 37 call $set64
      i32.const 5 i32.const 1 call $new call $later
      i32.const 1)
    (func (export "callback") (param i32 i32 i32) (result i32)
      call $get64 i32.wrap_i64 call $resolve i32.const 0)
    (func (export "many") (param i32) (result i32)
      i32.const 0 global.set $sum
      i32.const 5 local.get 0 call $new call $later
      loop
        call $yield drop
        global.get $sum local.get 0 i32.lt_u br_if 0
      end global.get $sum)
    (func (export "invalid") (param i32)
      local.get 0 i32.const 0 call $new call $yr drop)
    (func (export "self") call $index call $later)
    (global $left (mut i32) (i32.const 0))
    (global $right (mut i32) (i32.const 0))
    (global $turns (mut i32) (i32.const 0))
    (func (export "turns") (result i32) global.get $turns)
    (func (export "ping") (param i32)
      call $index global.set $left
      call $suspend drop
      loop
        global.get $turns i32.const 1 i32.add global.set $turns
        local.get 0 i32.const 1 i32.sub local.tee 0 if
          global.get $right call $sr drop br 1
        end
      end
      global.get $right call $later
      i32.const 44 call $resolve)
    (func (export "left") (param i32)
      call $index global.set $left
      loop
        call $suspend drop
        global.get $turns i32.const 1 i32.add global.set $turns
        global.get $right call $later
        local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
      end
      i32.const 41 call $resolve)
    (func (export "right") (param i32)
      call $index global.set $right
      loop
        global.get $left call $sr drop
        local.get 0 i32.const 1 i32.sub local.tee 0 br_if 0
      end
      i32.const 42 call $resolve)
    (func (export "sync-right") (result i32)
      call $index global.set $right
      global.get $left call $sr drop
      i32.const 43)
    (func (export "blocked") call $suspend drop))
  (core instance $a (instantiate $app (with "s" (instance $s)) (with "a" (instance $api))))
  (func (export "run") (param "n" u32) (result u32) (canon lift (core func $a "run")))
  (alias core export $a "callback" (core func $callback))
  (func (export "turns") (result u32) (canon lift (core func $a "turns")))
  (func (export "ping") async (param "n" u32) (result u32)
    (canon lift (core func $a "ping") async))
  (func (export "left") async (param "n" u32) (result u32)
    (canon lift (core func $a "left") async))
  (func (export "right") async (param "n" u32) (result u32)
    (canon lift (core func $a "right") async))
  (func (export "sync-right") (result u32) (canon lift (core func $a "sync-right")))
  (func (export "context") async (result u32)
    (canon lift (core func $a "begin") async (callback $callback)))
  (func (export "interact") (param "mode" u32) (result u32) (canon lift (core func $a "interact")))
  (func (export "channel") (param "mode" u32) (result u32) (canon lift (core func $a "channel")))
  (func (export "wide") (param "n" u64) (result u32) (canon lift (core func $a "wide")))
  (func (export "nested") (result u32) (canon lift (core func $a "nested")))
  (func (export "many") (param "n" u32) (result u32) (canon lift (core func $a "many")))
  (func (export "invalid") (param "n" u32) (canon lift (core func $a "invalid")))
  (func (export "self") (canon lift (core func $a "self")))
  (func (export "blocked") (canon lift (core func $a "blocked"))))
