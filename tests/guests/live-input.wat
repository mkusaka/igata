(component
  (type $items (stream u32))
  (type $message (future string))
  (type $pipe (future $items))
  (core module $heap (memory (export "mem") 1))
  (core instance $heap (instantiate $heap))
  (alias core export $heap "mem" (core memory $mem))
  (core func $take (canon future.read $pipe (memory $mem)))
  (core func $drop-p (canon future.drop-readable $pipe))
  (core func $gc-read (canon stream.read $items gc))
  (core func $pending (canon stream.read $items async gc))
  (core func $stop (canon stream.cancel-read $items async))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $wait (canon waitable-set.wait gc))
  (core func $wait-mem (canon waitable-set.wait (memory $mem)))
  (core func $release (canon waitable-set.drop))
  (core func $cancel (canon task.cancel))
  (core func $receive (canon stream.read $items (memory $mem)))
  (core func $await (canon future.read $message gc))
  (core func $drop-s (canon stream.drop-readable $items))
  (core func $drop-f (canon future.drop-readable $message))
  (core func $return (canon task.return (result u32)))
  (core func $return-gc (canon task.return (result u32) gc))
  (core func $return-text (canon task.return (result string) gc))
  (core module $app
    (type $values (array (mut i32)))
    (type $text (array i8))
    (type $cell (struct (field (mut (ref null $text)))))
    (import "" "mem" (memory 1))
    (import "" "take" (func $take (param i32 i32) (result i32)))
    (import "" "drop-p" (func $drop-p (param i32)))
    (import "" "gc-read" (func $gc-read (param i32 (ref $values) i32 i32) (result i32)))
    (import "" "pending" (func $pending (param i32 (ref $values) i32 i32) (result i32)))
    (import "" "stop" (func $stop (param i32) (result i32)))
    (import "" "new" (func $new (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "wait-mem" (func $wait-mem (param i32 i32) (result i32)))
    (import "" "wait" (func $wait (param i32) (result i32 i32 i32)))
    (import "" "release" (func $release (param i32)))
    (import "" "cancel" (func $cancel))
    (import "" "receive" (func $receive (param i32 i32 i32) (result i32)))
    (import "" "await" (func $await (param i32 (ref $cell)) (result i32)))
    (import "" "drop-s" (func $drop-s (param i32)))
    (import "" "drop-f" (func $drop-f (param i32)))
    (import "" "return" (func $return (param i32)))
    (import "" "return-gc" (func $return-gc (param i32)))
    (import "" "return-text" (func $return-text (param (ref $text))))
    (global $held (mut i32) (i32.const 0))
    (global $active-reader (mut i32) (i32.const 0))
    (func (export "drop-held") global.get $held call $release)
    (func (export "steal-read") global.get $active-reader call $stop drop)
    (func (export "move-read") global.get $active-reader i32.const 0 call $join)
    (func $ack (param i32)
      local.get 0 i32.const 6 i32.ne if unreachable end
      global.get $held call $release call $cancel)
    (func (export "stack-wait")
      call $new global.set $held
      global.get $held call $wait drop drop call $ack)
    (func (export "linear-wait")
      call $new global.set $held
      global.get $held i32.const 48 call $wait-mem call $ack)
    (func (export "bad-callback") (result i32) i32.const 2)
    (func (export "callback-wait") (result i32)
      call $new global.set $held
      global.get $held i32.const 4 i32.shl i32.const 2 i32.or)
    (func (export "callback") (param i32 i32 i32) (result i32)
      local.get 0 call $ack i32.const 0)
    (func (export "wait") (param $id i32) (param $expected i32)
      (local $dst (ref $values)) (local $set i32) (local $kind i32)
      (local $source i32) (local $status i32)
      local.get $id i32.const 5 array.new_default $values local.tee $dst
      i32.const 1 i32.const 3 call $pending i32.const -1 i32.ne if unreachable end
      local.get $id call $new local.tee $set call $join
      local.get $set call $wait local.set $status local.set $source local.set $kind
      local.get $id i32.const 0 call $join
      local.get $set call $release
      local.get $kind i32.const 6 i32.eq
      if
        local.get $id call $stop local.get $expected i32.ne if unreachable end
        local.get $id call $drop-s call $cancel return
      end
      local.get $kind i32.const 2 i32.ne if unreachable end
      local.get $source local.get $id i32.ne if unreachable end
      local.get $status local.get $expected i32.ne if unreachable end
      local.get $id call $drop-s
      local.get $dst i32.const 1 array.get $values call $return-gc)
    (func (export "bulk") (param i32) (local $dst (ref $values))
      local.get 0 i32.const 259 array.new_default $values local.tee $dst
      i32.const 1 i32.const 257 call $gc-read i32.const 4112 i32.ne if unreachable end
      local.get 0 i32.const 64 i32.const 513 call $receive i32.const 8208 i32.ne if unreachable end
      local.get 0 call $drop-s
      local.get $dst i32.const 1 array.get $values
      local.get $dst i32.const 257 array.get $values i32.add
      i32.const 64 i32.load i32.add i32.const 2112 i32.load i32.add call $return)
    (func (export "probe") (param i32)
      local.get 0 i32.const 16 i32.const 0 call $receive if unreachable end
      local.get 0 i32.const 16 i32.const 1 call $receive i32.const 16 i32.ne if unreachable end
      local.get 0 call $drop-s
      i32.const 16 i32.load call $return)
    (func (export "pipe") (param i32)
      local.get 0 i32.const 8 call $take if unreachable end
      local.get 0 call $drop-p
      i32.const 8 i32.load call $sum)
    (func $sum (export "sum") (param i32) (local $status i32)
      local.get 0 global.set $active-reader
      local.get 0 i32.const 16 i32.const 3 call $receive local.set $status
      local.get 0 call $drop-s
      local.get $status i32.const 4 i32.shr_u i32.const 3 i32.eq
      if (result i32)
        i32.const 16 i32.load i32.const 20 i32.load i32.add i32.const 24 i32.load i32.add
      else
        local.get $status
      end call $return)
    (func (export "text") (param i32) (local $dst (ref $cell))
      local.get 0 struct.new_default $cell local.tee $dst call $await if unreachable end
      local.get 0 call $drop-f
      local.get $dst struct.get $cell 0 ref.as_non_null call $return-text))
  (core instance $app (instantiate $app (with "" (instance
    (export "mem" (memory $mem))
    (export "take" (func $take)) (export "drop-p" (func $drop-p))
    (export "gc-read" (func $gc-read))
    (export "pending" (func $pending)) (export "stop" (func $stop))
    (export "new" (func $new)) (export "join" (func $join))
    (export "wait-mem" (func $wait-mem))
    (export "wait" (func $wait)) (export "release" (func $release))
    (export "cancel" (func $cancel))
    (export "receive" (func $receive)) (export "await" (func $await))
    (export "drop-s" (func $drop-s)) (export "drop-f" (func $drop-f))
    (export "return-gc" (func $return-gc))
    (export "return" (func $return)) (export "return-text" (func $return-text))))))
  (func (export "drop-held") (canon lift (core func $app "drop-held")))
  (func (export "steal-read") (canon lift (core func $app "steal-read")))
  (func (export "move-read") (canon lift (core func $app "move-read")))
  (func (export "stack-wait") async (canon lift (core func $app "stack-wait") async gc))
  (func (export "linear-wait") async (canon lift (core func $app "linear-wait") async))
  (alias core export $app "callback" (core func $callback))
  (func (export "bad-callback") async
    (canon lift (core func $app "bad-callback") async (callback $callback)))
  (func (export "callback-wait") async
    (canon lift (core func $app "callback-wait") async (callback $callback)))
  (func (export "wait") async (param "items" $items) (param "status" u32) (result u32)
    (canon lift (core func $app "wait") gc async))
  (func (export "pipe") async (param "input" $pipe) (result u32)
    (canon lift (core func $app "pipe") async))
  (func (export "bulk") async (param "items" $items) (result u32)
    (canon lift (core func $app "bulk") async))
  (func (export "probe") async (param "items" $items) (result u32)
    (canon lift (core func $app "probe") async))
  (func (export "sum") async (param "items" $items) (result u32)
    (canon lift (core func $app "sum") async))
  (func (export "text") async (param "message" $message) (result string)
    (canon lift (core func $app "text") async gc))
  (component $sibling
    (type $items (stream u32))
    (core module $heap (memory (export "mem") 1))
    (core instance $heap (instantiate $heap))
    (alias core export $heap "mem" (core memory $mem))
    (core func $read (canon stream.read $items (memory $mem)))
    (core func $drop (canon stream.drop-readable $items))
    (core func $finish (canon task.return (result u32)))
    (core module $m
      (import "" "mem" (memory 1))
      (import "" "read" (func $read (param i32 i32 i32) (result i32)))
      (import "" "drop" (func $drop (param i32)))
      (import "" "finish" (func $finish (param i32)))
      (func (export "run") (param i32)
        local.get 0 i32.const 32 i32.const 1 call $read i32.const 16 i32.ne if unreachable end
        local.get 0 call $drop
        i32.const 32 i32.load call $finish))
    (core instance $i (instantiate $m (with "" (instance
      (export "mem" (memory $mem)) (export "read" (func $read))
      (export "drop" (func $drop)) (export "finish" (func $finish))))))
    (func (export "run") async (param "items" $items) (result u32)
      (canon lift (core func $i "run") async)))
  (instance $sibling (instantiate $sibling))
  (alias export $sibling "run" (func $nested))
  (export "nested" (func $nested))
  (component $wide
    (type $messages (stream string))
    (core module $heap
      (memory (export "mem") i64 1)
      (global $first (mut i32) (i32.const 1))
      (func (export "alloc") (param i64 i64 i64 i64) (result i64)
        ;; Reject the first allocation by returning an unaligned address.
        global.get $first if i32.const 0 global.set $first i64.const 3 return end
        i64.const 128))
    (core instance $heap (instantiate $heap))
    (alias core export $heap "mem" (core memory $mem))
    (alias core export $heap "alloc" (core func $alloc))
    (core func $read (canon stream.read $messages string-encoding=latin1+utf16
      (memory $mem) (realloc $alloc)))
    (core func $drop (canon stream.drop-readable $messages))
    (core func $finish (canon task.return (result string) string-encoding=latin1+utf16
      (memory $mem)))
    (core module $m
      (import "" "mem" (memory i64 1))
      (import "" "read" (func $read (param i32 i64 i64) (result i64)))
      (import "" "drop" (func $drop (param i32)))
      (import "" "finish" (func $finish (param i64 i64)))
      (func (export "run") (param i32)
        local.get 0 i64.const 16 i64.const 1 call $read i64.const 16 i64.ne if unreachable end
        local.get 0 call $drop
        i64.const 16 i64.load i64.const 24 i64.load call $finish))
    (core instance $i (instantiate $m (with "" (instance
      (export "mem" (memory $mem)) (export "read" (func $read))
      (export "drop" (func $drop)) (export "finish" (func $finish))))))
    (func (export "run") async (param "messages" $messages) (result string)
      (canon lift (core func $i "run") async string-encoding=latin1+utf16 (memory $mem))))
  (instance $wide (instantiate $wide))
  (alias export $wide "run" (func $wide))
  (export "wide" (func $wide)))
