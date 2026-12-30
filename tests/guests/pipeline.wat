(component
  (component $producer
    (type $messages (stream string))
    (type $number (future u32))
    (core module $data
      (memory (export "mem") 1)
      (data (i32.const 80) "β🌲"))
    (core instance $d (instantiate $data))
    (alias core export $d "mem" (core memory $mem))
    (core func $stream (canon stream.new $messages))
    (core func $write (canon stream.write $messages async (memory $mem)))
    (core func $drop-stream (canon stream.drop-writable $messages))
    (core func $future (canon future.new $number))
    (core func $send (canon future.write $number async (memory $mem)))
    (core func $drop-future (canon future.drop-writable $number))
    (core func $new (canon waitable-set.new))
    (core func $drop (canon waitable-set.drop))
    (core func $join (canon waitable.join))
    (core func $poll (canon waitable-set.poll (memory $mem)))
    (core instance $env
      (export "mem" (memory $mem))
      (export "stream" (func $stream)) (export "write" (func $write))
      (export "future" (func $future)) (export "send" (func $send))
      (export "drop-stream" (func $drop-stream)) (export "drop-future" (func $drop-future))
      (export "new" (func $new)) (export "drop" (func $drop))
      (export "join" (func $join)) (export "poll" (func $poll)))
    (core module $producer
      (import "env" "mem" (memory 1))
      (import "env" "stream" (func $stream (result i64)))
      (import "env" "write" (func $write (param i32 i32 i32) (result i32)))
      (import "env" "drop-stream" (func $drop-stream (param i32)))
      (import "env" "future" (func $future (result i64)))
      (import "env" "send" (func $send (param i32 i32) (result i32)))
      (import "env" "drop-future" (func $drop-future (param i32)))
      (import "env" "new" (func $new (result i32)))
      (import "env" "drop" (func $drop (param i32)))
      (import "env" "join" (func $join (param i32 i32)))
      (import "env" "poll" (func $poll (param i32 i32) (result i32)))
      (global $writer (mut i32) (i32.const 0))
      (func (export "messages") (result i32) (local i64)
        call $stream local.tee 0 i64.const 32 i64.shr_u i32.wrap_i64 global.set $writer
        i32.const 0 i32.const 80 i32.store
        i32.const 4 i32.const 6 i32.store
        global.get $writer i32.const 0 i32.const 1 call $write
        i32.const -1 i32.ne if unreachable end
        local.get 0 i32.wrap_i64)
      (func (export "number") (result i32) (local i64)
        call $future local.tee 0 i64.const 32 i64.shr_u i32.wrap_i64 global.set $writer
        i32.const 0 i32.const 2026 i32.store
        global.get $writer i32.const 0 call $send i32.const -1 i32.ne if unreachable end
        local.get 0 i32.wrap_i64)
      (func (export "finish") (result i32) (local i32 i32)
        call $new local.set 0
        global.get $writer local.get 0 call $join
        local.get 0 i32.const 16 call $poll local.set 1
        local.get 1 i32.const 3 i32.eq
        if global.get $writer call $drop-stream
        else
          local.get 1 i32.const 5 i32.ne if unreachable end
          global.get $writer call $drop-future
        end
        local.get 0 call $drop i32.const 20 i32.load))
    (core instance $a (instantiate $producer (with "env" (instance $env))))
    (alias core export $a "messages" (core func $messages))
    (alias core export $a "number" (core func $number))
    (alias core export $a "finish" (core func $finish))
    (func (export "messages") (result $messages) (canon lift (core func $messages)))
    (func (export "number") (result $number) (canon lift (core func $number)))
    (func (export "finish") (result u32) (canon lift (core func $finish))))
  ;; Forward both read ends as opaque GC references through a third instance.
  (component $relay
    (type $messages (stream string))
    (type $number (future u32))
    (import "messages" (func $messages (result $messages)))
    (import "number" (func $number (result $number)))
    (core type $get (func (result externref)))
    (core func $messages (canon lower (func $messages) gc (core-type $get)))
    (core func $number (canon lower (func $number) gc (core-type $get)))
    (core instance $env
      (export "messages" (func $messages))
      (export "number" (func $number)))
    (core module $app
      (import "env" "messages" (func $messages (result externref)))
      (import "env" "number" (func $number (result externref)))
      (func (export "messages") (result externref) call $messages)
      (func (export "number") (result externref) call $number)
      (func (export "null") (result externref) ref.null extern))
    (core instance $a (instantiate $app (with "env" (instance $env))))
    (func (export "messages") (result $messages) (canon lift (core func $a "messages") gc))
    (func (export "number") (result $number) (canon lift (core func $a "number") gc))
    (func (export "null") (result $number) (canon lift (core func $a "null") gc)))
  (component $consumer
    (type $messages (stream string))
    (type $number (future u32))
    (import "messages" (func $messages (result $messages)))
    (import "number" (func $number (result $number)))
    (core module $data
      (memory (export "mem") 1)
      (func (export "alloc") (param i32 i32 i32 i32) (result i32) i32.const 1024))
    (core instance $d (instantiate $data))
    (alias core export $d "mem" (core memory $mem))
    (alias core export $d "alloc" (core func $alloc))
    (core func $messages (canon lower (func $messages)))
    (core func $number (canon lower (func $number)))
    (core func $read (canon stream.read $messages async string-encoding=utf16 (memory $mem) (realloc $alloc)))
    (core func $receive (canon future.read $number async (memory $mem)))
    (core func $drop-stream (canon stream.drop-readable $messages))
    (core func $drop-future (canon future.drop-readable $number))
    (core instance $env
      (export "mem" (memory $mem))
      (export "messages" (func $messages)) (export "read" (func $read))
      (export "number" (func $number)) (export "receive" (func $receive))
      (export "drop-stream" (func $drop-stream)) (export "drop-future" (func $drop-future)))
    (core module $app
      (import "env" "mem" (memory 1))
      (import "env" "messages" (func $messages (result i32)))
      (import "env" "number" (func $number (result i32)))
      (import "env" "read" (func $read (param i32 i32 i32) (result i32)))
      (import "env" "receive" (func $receive (param i32 i32) (result i32)))
      (import "env" "drop-stream" (func $drop-stream (param i32)))
      (import "env" "drop-future" (func $drop-future (param i32)))
      (func (export "text") (result i32) (local i32)
        call $messages local.tee 0 i32.const 32 i32.const 1 call $read
        i32.const 16 i32.ne if unreachable end
        local.get 0 call $drop-stream i32.const 32)
      (func (export "value") (result i32) (local i32)
        call $number local.tee 0 i32.const 32 call $receive if unreachable end
        local.get 0 call $drop-future i32.const 32 i32.load)
      (func (export "identity") (param i32) (result i32) local.get 0))
    (core instance $a (instantiate $app (with "env" (instance $env))))
    (alias core export $a "text" (core func $text))
    (alias core export $a "value" (core func $value))
    (alias core export $a "identity" (core func $identity))
    (func (export "text") (result string)
      (canon lift (core func $text) string-encoding=utf16 (memory $mem)))
    (func (export "value") (result u32) (canon lift (core func $value)))
    (func (export "identity") (param "messages" $messages) (result $messages)
      (canon lift (core func $identity))))
  (instance $p (instantiate $producer))
  (alias export $p "messages" (func $messages))
  (alias export $p "number" (func $number))
  (instance $r (instantiate $relay
    (with "messages" (func $messages)) (with "number" (func $number))))
  (alias export $r "messages" (func $via-messages))
  (alias export $r "number" (func $via-number))
  (instance $c (instantiate $consumer
    (with "messages" (func $via-messages)) (with "number" (func $via-number))))
  (export "relay" (instance $r))
  (export "source" (instance $p))
  (export "sink" (instance $c)))
