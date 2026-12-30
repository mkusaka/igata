(component
  (import "compute" (func $compute async (param "n" u32) (result u32)))
  (type $fixed (list u32 5))
  (type $map (map u32 u32))
  (import "total" (func $total async (param "values" $fixed) (result u32)))
  (import "fetch" (func $fetch async (result string)))
  (import "interrupt" (func $interrupt))
  (type $stream (stream u32))
  (type $future (future u32))
  (core module $data
    (memory (export "mem") 1)
    (data (i32.const 100) "abc")
    (func (export "realloc") (param i32 i32 i32 i32) (result i32) i32.const 2048))
  (core instance $d (instantiate $data))
  (alias core export $d "mem" (core memory $mem))
  (alias core export $d "realloc" (core func $realloc))
  (core func $total (canon lower (func $total) async (memory $mem)))
  (core func $fetch (canon lower (func $fetch) async (memory $mem) (realloc $realloc)))
  (core func $return-text (canon task.return (result string) (memory $mem)))
  (core func $compute (canon lower (func $compute) async (memory $mem)))
  (core func $interrupt (canon lower (func $interrupt)))
  (core func $get (canon context.get i32 0))
  (core func $set (canon context.set i32 0))
  (core func $resolve (canon task.return (result u32)))
  (core func $cancel (canon task.cancel))
  (core func $yield (canon thread.yield))
  (core func $inc (canon backpressure.inc))
  (core func $dec (canon backpressure.dec))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $drop (canon waitable-set.drop))
  (core func $poll (canon waitable-set.poll (memory $mem)))
  (core func $wait (canon waitable-set.wait (memory $mem)))
  (core func $finish (canon subtask.drop))
  (core func $stop (canon subtask.cancel async))
  (core type $two (func (param i32 i32) (result i32)))
  (core type $three (func (param i32 i32 i32) (result i32)))
  (core func $error (canon error-context.new (memory $mem) gc (core-type $two)))
  (core func $debug (canon error-context.debug-message (memory $mem) (realloc $realloc)))
  (core func $clear (canon error-context.drop))
  (core func $stream.new (canon stream.new $stream))
  (core func $stream.read (canon stream.read $stream async (memory $mem) gc (core-type $three)))
  (core func $stream.write (canon stream.write $stream async (memory $mem)))
  (core func $stream.cancel-read (canon stream.cancel-read $stream async))
  (core func $stream.cancel-write (canon stream.cancel-write $stream async))
  (core func $stream.drop-readable (canon stream.drop-readable $stream))
  (core func $stream.drop-writable (canon stream.drop-writable $stream))
  (core func $stream.forward (canon stream.forward $stream))
  (core func $future.new (canon future.new $future))
  (core func $future.read (canon future.read $future async (memory $mem)))
  (core func $future.write (canon future.write $future async (memory $mem) gc (core-type $two)))
  (core func $future.cancel-read (canon future.cancel-read $future async))
  (core func $future.cancel-write (canon future.cancel-write $future async))
  (core func $future.drop-readable (canon future.drop-readable $future))
  (core func $future.drop-writable (canon future.drop-writable $future))
  (core func $future.forward (canon future.forward $future))
  (core instance $ops
    (export "total" (func $total))
    (export "fetch" (func $fetch))
    (export "return-text" (func $return-text))
    (export "compute" (func $compute))
    (export "get" (func $get))
    (export "set" (func $set))
    (export "resolve" (func $resolve))
    (export "cancel" (func $cancel))
    (export "interrupt" (func $interrupt))
    (export "yield" (func $yield))
    (export "inc" (func $inc))
    (export "dec" (func $dec))
    (export "new" (func $new))
    (export "join" (func $join))
    (export "drop" (func $drop))
    (export "poll" (func $poll))
    (export "wait" (func $wait))
    (export "finish" (func $finish))
    (export "stop" (func $stop))
    (export "error" (func $error))
    (export "debug" (func $debug))
    (export "clear" (func $clear))
    (export "stream.new" (func $stream.new))
    (export "stream.read" (func $stream.read))
    (export "stream.write" (func $stream.write))
    (export "stream.cancel-read" (func $stream.cancel-read))
    (export "stream.cancel-write" (func $stream.cancel-write))
    (export "stream.drop-readable" (func $stream.drop-readable))
    (export "stream.drop-writable" (func $stream.drop-writable))
    (export "stream.forward" (func $stream.forward))
    (export "future.new" (func $future.new))
    (export "future.read" (func $future.read))
    (export "future.write" (func $future.write))
    (export "future.cancel-read" (func $future.cancel-read))
    (export "future.cancel-write" (func $future.cancel-write))
    (export "future.drop-readable" (func $future.drop-readable))
    (export "future.drop-writable" (func $future.drop-writable))
    (export "future.forward" (func $future.forward))
    (export "mem" (memory $mem)))
  (core module $app
    (import "ops" "total" (func $total (param i32 i32) (result i32)))
    (import "ops" "fetch" (func $fetch (param i32) (result i32)))
    (import "ops" "return-text" (func $return-text (param i32 i32)))
    (import "ops" "mem" (memory 1))
    (import "ops" "compute" (func $compute (param i32 i32) (result i32)))
    (import "ops" "get" (func $get (result i32)))
    (import "ops" "set" (func $set (param i32)))
    (import "ops" "resolve" (func $resolve (param i32)))
    (import "ops" "cancel" (func $cancel))
    (import "ops" "interrupt" (func $interrupt))
    (import "ops" "yield" (func $yield (result i32)))
    (import "ops" "inc" (func $inc))
    (import "ops" "dec" (func $dec))
    (import "ops" "new" (func $new (result i32)))
    (import "ops" "join" (func $join (param i32 i32)))
    (import "ops" "drop" (func $drop (param i32)))
    (import "ops" "poll" (func $poll (param i32 i32) (result i32)))
    (import "ops" "wait" (func $wait (param i32 i32) (result i32)))
    (import "ops" "finish" (func $finish (param i32)))
    (import "ops" "stop" (func $stop (param i32) (result i32)))
    (import "ops" "error" (func $error (param i32 i32) (result i32)))
    (import "ops" "debug" (func $debug (param i32 i32)))
    (import "ops" "clear" (func $clear (param i32)))
    (import "ops" "stream.new" (func $stream.new (result i64)))
    (import "ops" "stream.read" (func $stream.read (param i32 i32 i32) (result i32)))
    (import "ops" "stream.write" (func $stream.write (param i32 i32 i32) (result i32)))
    (import "ops" "stream.cancel-read" (func $stream.cancel-read (param i32) (result i32)))
    (import "ops" "stream.cancel-write" (func $stream.cancel-write (param i32) (result i32)))
    (import "ops" "stream.drop-readable" (func $stream.drop-readable (param i32)))
    (import "ops" "stream.drop-writable" (func $stream.drop-writable (param i32)))
    (import "ops" "stream.forward" (func $stream.forward (param i32 i32)))
    (import "ops" "future.new" (func $future.new (result i64)))
    (import "ops" "future.read" (func $future.read (param i32 i32) (result i32)))
    (import "ops" "future.write" (func $future.write (param i32 i32) (result i32)))
    (import "ops" "future.cancel-read" (func $future.cancel-read (param i32) (result i32)))
    (import "ops" "future.cancel-write" (func $future.cancel-write (param i32) (result i32)))
    (import "ops" "future.drop-readable" (func $future.drop-readable (param i32)))
    (import "ops" "future.drop-writable" (func $future.drop-writable (param i32)))
    (import "ops" "future.forward" (func $future.forward (param i32 i32)))
    (global $w (mut i32) (i32.const 0))
    (func $check (param i32 i32)
      local.get 0 local.get 1 i32.ne if unreachable end)
    (func (export "total") (param i32 i32 i32 i32 i32)
      i32.const 128 local.get 0 i32.store
      i32.const 132 local.get 1 i32.store
      i32.const 136 local.get 2 i32.store
      i32.const 140 local.get 3 i32.store
      i32.const 144 local.get 4 i32.store
      i32.const 128 i32.const 148 call $total i32.const 2 call $check
      i32.const 148 i32.load call $resolve)
    (func (export "echo") (param i32 i32) (result i32)
      i32.const 160 local.get 0 i32.store
      i32.const 164 local.get 1 i32.store i32.const 160)
    (func (export "fetch") (local $pending i32)
      i32.const 456 call $set
      i32.const 24 call $fetch i32.const 4 i32.shr_u local.set $pending
      call $new global.set $w
      local.get $pending global.get $w call $join
      global.get $w i32.const 48 call $wait i32.const 1 call $check
      call $get i32.const 456 call $check
      local.get $pending call $finish global.get $w call $drop
      i32.const 24 i32.load i32.const 28 i32.load call $return-text)
    (func (export "pressure") call $inc)
    (func (export "relax") call $dec)
    (func (export "start") (param i32) (result i32) (local $status i32)
      call $inc call $dec
      call $get i32.const 0 call $check
      local.get 0 call $set
      local.get 0 i32.const 8 call $compute local.tee $status
      i32.const 2 i32.eq
      if i32.const 8 i32.load call $resolve i32.const 0 return end
      call $new global.set $w
      local.get $status i32.const 4 i32.shr_u global.get $w call $join
      global.get $w i32.const 4 i32.shl i32.const 2 i32.or)
    (func (export "callback") (param i32 i32 i32) (result i32)
      local.get 0 i32.const 6 i32.eq if call $cancel i32.const 0 return end
      local.get 0 i32.eqz if call $get call $resolve i32.const 0 return end
      local.get 0 i32.const 1 call $check
      local.get 2 i32.const 2 call $check
      local.get 1 call $finish global.get $w call $drop
      i32.const 8 i32.load call $get i32.add call $resolve i32.const 0)
    (global $done (mut i32) (i32.const 0))
    (func (export "completed") (result i32) global.get $done)
    (func (export "early") (param i32)
      local.get 0 call $resolve
      call $yield drop
      call $yield drop
      global.get $done i32.const 1 i32.add global.set $done)
    (func (export "early-callback") (param i32) (result i32)
      local.get 0 call $resolve i32.const 1)
    (func (export "after") (param i32 i32 i32) (result i32)
      global.get $done i32.const 1 i32.add global.set $done i32.const 0)
    (func (export "cancel-interrupt") (param i32 i32 i32) (result i32)
      local.get 0 i32.const 6 call $check
      call $cancel
      call $interrupt
      loop br 0 end
      unreachable)
    (func (export "cancel-cleanup") (param i32 i32 i32) (result i32)
      local.get 0 i32.const 6 i32.eq if call $cancel i32.const 1 return end
      local.get 0 i32.const 0 call $check
      global.get $done i32.const 1 i32.add global.set $done i32.const 0)
    (func (export "cancel-stack-cleanup") (local $set i32)
      call $yield drop
      call $new local.set $set
      local.get $set i32.const 16 call $poll i32.const 6 call $check
      local.get $set call $drop
      call $cancel
      call $yield drop
      global.get $done i32.const 1 i32.add global.set $done)
    (func (export "pause") (param i32) (result i32) local.get 0 call $set i32.const 1)
    (func (export "direct") (param i32) (local $id i32)
      local.get 0 i32.const 8 call $compute i32.const 4 i32.shr_u local.set $id
      call $new global.set $w
      local.get $id global.get $w call $join
      global.get $w i32.const 16 call $poll i32.const 0 call $check
      global.get $w i32.const 16 call $wait i32.const 1 call $check
      i32.const 16 i32.load local.get $id call $check
      i32.const 20 i32.load i32.const 2 call $check
      local.get $id call $finish global.get $w call $drop
      call $yield drop i32.const 8 i32.load call $resolve)
    (global $pending (mut i32) (i32.const 0))
    (func (export "unfinished")
      i32.const 33 i32.const 8 call $compute i32.const 4 i32.shr_u global.set $pending
      global.get $pending call $finish)
    (func (export "cancel-later") (result i32)
      global.get $pending call $stop i32.const -1 call $check
      call $new global.set $w
      global.get $pending global.get $w call $join
      global.get $w i32.const 16 call $poll i32.const 1 call $check
      i32.const 16 i32.load global.get $pending call $check
      global.get $pending call $finish
      global.get $w call $drop
      i32.const 20 i32.load)
    (func (export "cancel") (param i32) (local $id i32)
      local.get 0 i32.const 8 call $compute i32.const 4 i32.shr_u local.tee $id
      call $stop call $resolve local.get $id call $finish)
    (func (export "bad") (param i32) local.get 0 call $resolve local.get 0 call $resolve)
    (func (export "missing") (param i32))
    (func (export "debug") (result i32) (local $err i32)
      i32.const 100 i32.const 3 call $error local.tee $err
      i32.const 32 call $debug local.get $err call $clear
      i32.const 36 i32.load i32.const 3 call $check
      i32.const 32 i32.load i32.load8_u)
    (func (export "stream") (param i32) (result i32) (local i64 i32 i32 i32)
      call $stream.new local.tee 1 i32.wrap_i64 local.set 2
      local.get 1 i64.const 32 i64.shr_u i32.wrap_i64 local.set 3
      local.get 2 i32.const 64 i32.const 1 call $stream.read i32.const -1 call $check
      local.get 2 call $stream.cancel-read i32.const 2 call $check
      i32.const 40 local.get 0 i32.store
      local.get 3 i32.const 40 i32.const 1 call $stream.write i32.const -1 call $check
      call $new local.set 4
      local.get 3 local.get 4 call $join
      local.get 2 i32.const 64 i32.const 4 call $stream.read i32.const 16 call $check
      local.get 4 i32.const 16 call $poll i32.const 3 call $check
      i32.const 16 i32.load local.get 3 call $check
      i32.const 20 i32.load i32.const 16 call $check
      local.get 3 call $stream.drop-writable
      local.get 2 i32.const 48 i32.const 2 call $stream.read i32.const 1 call $check
      local.get 2 call $stream.drop-readable
      local.get 4 call $drop
      i32.const 64 i32.load)
    (func (export "future") (param i32) (result i32) (local i64 i64 i32 i32 i32)
      call $future.new local.set 1 call $future.new local.set 2
      local.get 1 i32.wrap_i64 local.get 2 i64.const 32 i64.shr_u i32.wrap_i64 call $future.forward
      local.get 1 i64.const 32 i64.shr_u i32.wrap_i64 local.set 3
      local.get 2 i32.wrap_i64 local.set 4
      local.get 4 i32.const 64 call $future.read i32.const -1 call $check
      i32.const 40 local.get 0 i32.store
      local.get 3 i32.const 40 call $future.write i32.const 0 call $check
      call $new local.set 5
      local.get 4 local.get 5 call $join
      local.get 5 i32.const 16 call $poll i32.const 4 call $check
      local.get 3 call $future.drop-writable
      local.get 4 call $future.drop-readable
      local.get 5 call $drop i32.const 64 i32.load)
    (func (export "sum") (param i32) (result i32)
      local.get 0 i32.const 64 i32.const 2 call $stream.read i32.const 32 call $check
      local.get 0 call $stream.drop-readable
      i32.const 64 i32.load i32.const 68 i32.load i32.add)
    (global $writer (mut i32) (i32.const 0))
    (func (export "provide") (param i32) (result i32) (local i64)
      call $stream.new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64 global.set $writer
      i32.const 80 local.get 0 i32.store
      i32.const 84 i32.const 13 i32.store
      global.get $writer i32.const 80 i32.const 2 call $stream.write i32.const -1 call $check
      local.get 1 i32.wrap_i64)
    (func (export "collect") (result i32)
      call $new global.set $w
      global.get $writer global.get $w call $join
      global.get $w i32.const 16 call $poll i32.const 3 call $check
      global.get $writer call $stream.drop-writable
      global.get $w call $drop i32.const 20 i32.load)
    (func (export "bad-read") (param i32)
      local.get 0 i32.const 32 i32.const 1 call $stream.read drop)
    (func (export "bad-set")
      call $new global.set $w
      global.get $w i32.const 65532 call $poll drop)
    (func (export "await") (param i32) (result i32)
      local.get 0 i32.const 64 call $future.read i32.const 0 call $check
      local.get 0 call $future.drop-readable i32.const 64 i32.load))
  (core instance $a (instantiate $app (with "ops" (instance $ops))))
  (alias core export $a "total" (core func $app-total))
  (alias core export $a "echo" (core func $echo))
  (func (export "total") async (param "values" $fixed) (result u32)
    (canon lift (core func $app-total) async))
  (func (export "echo-map") (param "input" $map) (result $map)
    (canon lift (core func $echo) (memory $mem) (realloc $realloc)))
  (alias core export $a "fetch" (core func $app-fetch))
  (alias core export $a "pressure" (core func $pressure))
  (alias core export $a "relax" (core func $relax))
  (func (export "fetch-text") async (result string)
    (canon lift (core func $app-fetch) async (memory $mem)))
  (func (export "pressure") (canon lift (core func $pressure)))
  (func (export "relax") (canon lift (core func $relax)))
  (alias core export $a "provide" (core func $provide))
  (alias core export $a "collect" (core func $collect))
  (alias core export $a "bad-read" (core func $bad-read))
  (alias core export $a "bad-set" (core func $bad-set))
  (func (export "provide") (param "n" u32) (result $stream) (canon lift (core func $provide)))
  (func (export "collect") (result u32) (canon lift (core func $collect)))
  (func (export "bad-read") (param "n" u32) (canon lift (core func $bad-read)))
  (func (export "bad-set") (canon lift (core func $bad-set)))
  (alias core export $a "after" (core func $after))
  (func (export "early") async (param "n" u32) (result u32)
    (canon lift (core func $a "early") async))
  (func (export "early-callback") async (param "n" u32) (result u32)
    (canon lift (core func $a "early-callback") async (callback $after)))
  (func (export "completed") (result u32) (canon lift (core func $a "completed")))
  (alias core export $a "callback" (core func $app-callback))
  (alias core export $a "start" (core func $app-start))
  (func (export "start") async (param "n" u32) (result u32)
    (canon lift (core func $app-start) async (callback $app-callback)))
  (alias core export $a "pause" (core func $app-pause))
  (func (export "pause") async (param "n" u32) (result u32)
    (canon lift (core func $app-pause) async (callback $app-callback)))
  (alias core export $a "cancel-interrupt" (core func $cancel-interrupt))
  (func (export "cancel-interrupt") async (param "n" u32) (result u32)
    (canon lift (core func $app-pause) async (callback $cancel-interrupt)))
  (alias core export $a "cancel-cleanup" (core func $cancel-cleanup))
  (func (export "cancel-cleanup") async (param "n" u32) (result u32)
    (canon lift (core func $app-pause) async (callback $cancel-cleanup)))
  (func (export "cancel-stack-cleanup") async
    (canon lift (core func $a "cancel-stack-cleanup") async))
  (alias core export $a "direct" (core func $app-direct))
  (func (export "direct") async (param "n" u32) (result u32)
    (canon lift (core func $app-direct) async))
  (alias core export $a "unfinished" (core func $unfinished))
  (alias core export $a "cancel-later" (core func $cancel-later))
  (func (export "unfinished") (canon lift (core func $unfinished)))
  (func (export "cancel-later") (result u32) (canon lift (core func $cancel-later)))
  (alias core export $a "cancel" (core func $app-cancel))
  (func (export "cancel") async (param "n" u32) (result u32)
    (canon lift (core func $app-cancel) async))
  (alias core export $a "bad" (core func $app-bad))
  (func (export "bad") async (param "n" u32) (result u32)
    (canon lift (core func $app-bad) async))
  (alias core export $a "missing" (core func $app-missing))
  (func (export "missing") async (param "n" u32) (result u32)
    (canon lift (core func $app-missing) async))
  (alias core export $a "debug" (core func $app-debug))
  (func (export "debug") (result u32)
    (canon lift (core func $app-debug)))
  (alias core export $a "stream" (core func $app-stream))
  (func (export "stream") (param "n" u32) (result u32)
    (canon lift (core func $app-stream)))
  (alias core export $a "future" (core func $app-future))
  (func (export "future") (param "n" u32) (result u32)
    (canon lift (core func $app-future)))
  (alias core export $a "sum" (core func $app-sum))
  (func (export "sum") (param "values" $stream) (result u32)
    (canon lift (core func $app-sum)))
  (alias core export $a "await" (core func $app-await))
  (func (export "await") (param "input" $future) (result u32)
    (canon lift (core func $app-await)))
)
