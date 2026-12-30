(component
  (import "host" (func $host async (param "arg" u32) (result u32)))
  (component $service
    (import "host" (func $host async (param "arg" u32) (result u32)))
    (core module $data (memory (export "m") 1) (table (export "entries") 2 funcref))
    (core instance $d (instantiate $data))
    (alias core export $d "m" (core memory $m))
    (alias core export $d "entries" (core table $entries))
    (core type $entry (func (param i32)))
    (core func $create (canon thread.new-indirect $entry $entries))
    (core func $later (canon thread.resume-later))
    (core func $suspend (canon thread.suspend))
    (type $data-in (future u32))
    (core func $read (canon future.read $data-in (memory $m)))
    (core func $release (canon future.drop-readable $data-in))
    (core func $hold (canon backpressure.inc))
    (core func $open (canon backpressure.dec))
    (core func $resolve (canon task.return (result u32)))
    (core func $cancel (canon task.cancel))
    (core func $yield (canon thread.yield))
    (core func $index (canon thread.index))
    (core func $host (canon lower (func $host) async (memory $m)))
    (core func $new (canon waitable-set.new))
    (core func $join (canon waitable.join))
    (core func $events (canon waitable-set.wait gc))
    (core func $wait (canon waitable-set.wait (memory $m)))
    (core func $drop (canon waitable-set.drop))
    (core func $finish (canon subtask.drop))
    (core instance $ops
      (export "hold" (func $hold)) (export "open" (func $open))
      (export "create" (func $create))
      (export "later" (func $later))
      (export "suspend" (func $suspend))
      (export "index" (func $index))
      (export "read" (func $read)) (export "release" (func $release))
      (export "resolve" (func $resolve)) (export "cancel" (func $cancel))
      (export "yield" (func $yield)) (export "host" (func $host))
      (export "new" (func $new)) (export "join" (func $join))
      (export "events" (func $events))
      (export "wait" (func $wait)) (export "drop" (func $drop))
      (export "finish" (func $finish)))
    (core module $work
      (import "ops" "hold" (func $hold))
      (import "ops" "open" (func $open))
      (import "data" "entries" (table 2 funcref))
      (import "ops" "create" (func $create (param i32 i32) (result i32)))
      (import "ops" "later" (func $later (param i32)))
      (import "ops" "suspend" (func $suspend (result i32)))
      (import "data" "m" (memory 1))
      (import "ops" "read" (func $read (param i32 i32) (result i32)))
      (import "ops" "release" (func $release (param i32)))
      (import "ops" "resolve" (func $resolve (param i32)))
      (import "ops" "cancel" (func $cancel))
      (import "ops" "index" (func $index (result i32)))
      (import "ops" "yield" (func $yield (result i32)))
      (import "ops" "host" (func $host (param i32 i32) (result i32)))
      (import "ops" "new" (func $new (result i32)))
      (import "ops" "join" (func $join (param i32 i32)))
      (import "ops" "events" (func $events (param i32) (result i32 i32 i32)))
      (import "ops" "wait" (func $wait (param i32 i32) (result i32)))
      (import "ops" "drop" (func $drop (param i32)))
      (import "ops" "finish" (func $finish (param i32)))
      (func (export "hold") call $hold)
      (func (export "open") call $open)
      (global $state (mut i32) (i32.const 0))
      (func (export "receive") (param i32)
        local.get 0 i32.const 48 call $read if unreachable end
        local.get 0 call $release
        i32.const 48 i32.load call $resolve)
      (type $work (func (param i32) (result i32)))
      (type $cont (cont $work))
      (elem declare func $inside)
      (func $pause (type $work)
        local.get 0 ref.func $inside cont.new $cont resume $cont)
      (type $wait-fn (func (result i32)))
      (type $wait-chain (cont $wait-fn))
      (elem declare func $tail)
      (func $tail (type $wait-fn) return_call $yield)
      (func $inside (type $work) (local i32)
        call $index local.set 1
        ref.func $tail cont.new $wait-chain resume $wait-chain drop
        call $index local.get 1 i32.ne if unreachable end
        local.get 0 i32.const 77 i32.eq if unreachable end
        local.get 0 i32.const 3 i32.mul)
      (global $parent (mut i32) i32.const 0)
      (elem (i32.const 0) func $worker $second)
      (func $second (param i32) (local $id i32) (local $set i32)
        local.get 0 i32.const 12 call $host i32.const 4 i32.shr_u local.tee $id
        call $new local.tee $set call $join
        local.get $set i32.const 24 call $wait i32.const 1 i32.ne if unreachable end
        local.get $id call $finish local.get $set call $drop
        i32.const 12 i32.load global.set $state)
      (func $worker (param i32)
        local.get 0 call $pause call $pause global.set $state
        global.get $parent call $later)
      (func (export "single") (param i32) local.get 0 call $pause call $resolve)
      (func (export "stack") (param i32)
        call $index global.set $parent
        i32.const 0 local.get 0 call $create call $later
        call $suspend drop
        global.get $state call $resolve)
      (func (export "start") (param i32) (result i32)
        local.get 0 global.set $state
        local.get 0 i32.const 501 i32.eq if
          i32.const 511 call $resolve
        end i32.const 1)
      (func (export "callback") (param i32 i32 i32) (result i32)
        global.get $state i32.const 501 i32.eq if i32.const 0 return end
        local.get 0 i32.const 6 i32.eq if call $cancel else
          global.get $state i32.const 10 i32.add call $resolve
        end i32.const 0)
      (func (export "io") (param i32) (local $id i32) (local $set i32)
        local.get 0 i32.const 100 i32.eq if
          i32.const 1 i32.const 101 call $create call $later
        end
        local.get 0 i32.const 8 call $host i32.const 4 i32.shr_u local.tee $id
        call $new local.tee $set call $join
        local.get 0 i32.const 100 i32.eq local.get 0 i32.const 1 i32.and i32.or if
          local.get $set call $events
          i32.const 2 i32.ne if unreachable end
          local.get $id i32.ne if unreachable end
          i32.const 1 i32.ne if unreachable end
        else
          local.get $set i32.const 16 call $wait i32.const 1 i32.ne if unreachable end
        end
        local.get $id call $finish local.get $set call $drop
        i32.const 8 i32.load
        local.get 0 i32.const 100 i32.eq if (result i32) global.get $state else i32.const 0 end
        i32.add call $resolve))
    (core instance $i (instantiate $work (with "data" (instance $d)) (with "ops" (instance $ops))))
    (alias core export $i "callback" (core func $callback))
    (func (export "hold") (canon lift (core func $i "hold")))
    (func (export "open") (canon lift (core func $i "open")))
    (func (export "receive") async (param "message" $data-in) (result u32)
      (canon lift (core func $i "receive") async))
    (func (export "single") async (param "arg" u32) (result u32)
      (canon lift (core func $i "single") async))
    (func (export "stack") async (param "arg" u32) (result u32)
      (canon lift (core func $i "stack") async))
    (func (export "callback") async (param "arg" u32) (result u32)
      (canon lift (core func $i "start") async (callback $callback)))
    (func (export "io") async (param "arg" u32) (result u32)
      (canon lift (core func $i "io") async)))
  (instance $s (instantiate $service (with "host" (func $host))))
  (alias export $s "hold" (func $hold))
  (alias export $s "open" (func $open))
  (export "hold" (func $hold))
  (export "open" (func $open))
  (alias export $s "stack" (func $stack))
  (alias export $s "callback" (func $callback))
  (alias export $s "io" (func $io))
  (core module $data (memory (export "m") 1))
  (core instance $d (instantiate $data))
  (alias core export $d "m" (core memory $m))
  (alias export $s "receive" (func $receive))
  (type $data-out (future u32))
  (core func $make (canon future.new $data-out))
  (core func $write (canon future.write $data-out (memory $m)))
  (core func $release (canon future.drop-writable $data-out))
  (core func $receive (canon lower (func $receive) async (memory $m)))
  (core func $single (canon lower (func $s "single") async (memory $m)))
  (core func $stack (canon lower (func $stack) async (memory $m)))
  (core func $callback (canon lower (func $callback) async (memory $m)))
  (core func $io (canon lower (func $io) async (memory $m)))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $wait (canon waitable-set.wait (memory $m)))
  (core func $poll (canon waitable-set.poll (memory $m)))
  (core func $drop (canon waitable-set.drop))
  (core func $finish (canon subtask.drop))
  (core func $cancel (canon subtask.cancel))
  (core instance $api
    (export "make" (func $make)) (export "write" (func $write))
    (export "release" (func $release)) (export "receive" (func $receive))
    (export "single" (func $single))
    (export "stack" (func $stack)) (export "callback" (func $callback)) (export "io" (func $io))
    (export "new" (func $new)) (export "join" (func $join)) (export "cancel" (func $cancel))
    (export "wait" (func $wait)) (export "poll" (func $poll)) (export "drop" (func $drop))
    (export "finish" (func $finish)))
  (core module $caller
    (import "data" "m" (memory 1))
    (import "api" "make" (func $make (result i64)))
    (import "api" "write" (func $write (param i32 i32) (result i32)))
    (import "api" "release" (func $release (param i32)))
    (import "api" "receive" (func $receive (param i32 i32) (result i32)))
    (import "api" "single" (func $single (param i32 i32) (result i32)))
    (import "api" "stack" (func $stack (param i32 i32) (result i32)))
    (import "api" "callback" (func $callback (param i32 i32) (result i32)))
    (import "api" "io" (func $io (param i32 i32) (result i32)))
    (import "api" "new" (func $new (result i32)))
    (import "api" "join" (func $join (param i32 i32)))
    (import "api" "wait" (func $wait (param i32 i32) (result i32)))
    (import "api" "poll" (func $poll (param i32 i32) (result i32)))
    (import "api" "drop" (func $drop (param i32)))
    (import "api" "finish" (func $finish (param i32)))
    (import "api" "cancel" (func $cancel (param i32) (result i32)))
    (global $pending (mut i32) (i32.const 0))
    (func (export "deliver") (param i32) (local i64 i32)
      call $make local.tee 1 i32.wrap_i64 i32.const 32 call $receive
      i32.const 4 i32.shr_u global.set $pending
      global.get $pending i32.eqz if unreachable end
      i32.const 56 local.get 0 i32.store
      local.get 1 i64.const 32 i64.shr_u i32.wrap_i64 local.tee 2
      i32.const 56 call $write if unreachable end
      local.get 2 call $release)
    (func (export "start") (param i32 i32) (result i32) (local $status i32)
      local.get 0 i32.eqz if
        local.get 1 i32.const 32 call $stack local.set $status
      else local.get 0 i32.const 1 i32.eq if
        local.get 1 i32.const 32 call $callback local.set $status
      else
        local.get 1 i32.const 32 call $io local.set $status
      end end
      local.get $status i32.const 4 i32.shr_u global.set $pending
      local.get $status i32.const 15 i32.and)
    (func (export "cancel") (result i32)
      global.get $pending call $cancel global.get $pending call $finish)
    (func (export "submit") (param i32 i32) (result i32)
      local.get 0 local.get 1 call $single i32.const 4 i32.shr_u)
    (func (export "collect") (param i32 i32) (result i32) (local $set i32)
      local.get 0 call $new local.tee $set call $join
      local.get $set i32.const 0 call $wait i32.const 1 i32.ne if unreachable end
      local.get 0 call $finish local.get $set call $drop local.get 1 i32.load)
    (func (export "progress") (result i32) (local $set i32) (local $event i32)
      global.get $pending call $new local.tee $set call $join
      local.get $set i32.const 0 call $poll local.set $event
      global.get $pending i32.const 0 call $join
      local.get $set call $drop
      local.get $event if (result i32) i32.const 4 i32.load else i32.const 0 end)
    (func (export "finish") (param i32) (result i32) (local $set i32)
      global.get $pending call $new local.tee $set call $join
      local.get 0 if local.get $set i32.const 0 call $poll if unreachable end end
      local.get $set i32.const 0 call $wait i32.const 1 i32.ne if unreachable end
      i32.const 0 i32.load global.get $pending i32.ne if unreachable end
      global.get $pending call $finish local.get $set call $drop
      i32.const 32 i32.load))
  (core instance $c (instantiate $caller (with "data" (instance $d)) (with "api" (instance $api))))
  (func (export "submit") (param "n" u32) (param "dst" u32) (result u32) (canon lift (core func $c "submit")))
  (func (export "collect") (param "task" u32) (param "dst" u32) (result u32) (canon lift (core func $c "collect")))
  (func (export "deliver") (param "n" u32) (canon lift (core func $c "deliver")))
  (func (export "start") (param "mode" u32) (param "arg" u32) (result u32) (canon lift (core func $c "start")))
  (func (export "progress") (result u32) (canon lift (core func $c "progress")))
  (func (export "finish") (param "poll" u32) (result u32) (canon lift (core func $c "finish")))
  (func (export "cancel") (result u32) (canon lift (core func $c "cancel"))))
