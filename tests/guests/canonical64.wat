(component
  (import "echo" (func $echo (param "s" string) (result string)))
  (import "fetch" (func $fetch async (result string)))
  (component $consumer
    (type $text (stream string))
    (core module $heap
      (memory (export "memory") 1)
      (global $top (mut i32) (i32.const 128))
      (func (export "alloc") (param i32 i32 i32 i32) (result i32)
        global.get $top global.get $top local.get 3 i32.add global.set $top))
    (core instance $h (instantiate $heap))
    (alias core export $h "memory" (core memory $m))
    (alias core export $h "alloc" (core func $alloc))
    (core func $read (canon stream.read $text async (memory $m) (realloc $alloc)))
    (core func $close (canon stream.drop-readable $text))
    (core instance $ops
      (export "read" (func $read)) (export "close" (func $close)))
    (core module $reader
      (import "heap" "memory" (memory 1))
      (import "ops" "read" (func $read (param i32 i32 i32) (result i32)))
      (import "ops" "close" (func $close (param i32)))
      (func (export "consume") (param i32) (result i32)
        local.get 0 i32.const 0 i32.const 1 call $read i32.const 16 i32.ne if unreachable end
        local.get 0 i32.const 8 i32.const 1 call $read i32.const 16 i32.ne if unreachable end
        local.get 0 call $close
        i32.const 0 i32.load i32.load8_u i32.const 97 i32.ne if unreachable end
        i32.const 8 i32.load i32.load i32.const 0xb28c9ff0 i32.ne if unreachable end
        i32.const 4 i32.load i32.const 12 i32.load i32.add))
    (core instance $i (instantiate $reader (with "heap" (instance $h)) (with "ops" (instance $ops))))
    (func (export "consume") (param "input" $text) (result u32)
      (canon lift (core func $i "consume"))))
  (instance $c (instantiate $consumer))
  (alias export $c "consume" (func $consume))
  (core func $consume (canon lower (func $consume)))
  (type $text (stream string))
  (core module $heap
    (memory (export "m32") 1)
    (memory (export "m64") i64 1)
    (global $top (mut i64) (i64.const 1024))
    (func (export "alloc") (param i64 i64 i64 i64) (result i64) (local i64)
      global.get $top i64.const 7 i64.add i64.const -8 i64.and local.tee 4
      local.get 3 i64.add global.set $top local.get 4)
    (func (export "invalid-alloc") (param i64 i64 i64 i64) (result i64) i64.const 0x100000008)
    (func (export "alloc32") (param i32 i32 i32 i32) (result i32) i32.const 256))
  (core instance $h (instantiate $heap))
  (alias core export $h "m32" (core memory $small))
  (alias core export $h "m64" (core memory $m))
  (alias core export $h "alloc" (core func $alloc))
  (alias core export $h "alloc32" (core func $alloc32))
  (alias core export $h "invalid-alloc" (core func $bad))
  (core func $echo (canon lower (func $echo) (memory $m) (realloc $alloc)))
  (core func $fetch (canon lower (func $fetch) async (memory $m) (realloc $alloc)))
  (core func $finish (canon subtask.drop))
  (core func $return (canon task.return (result string) (memory $m)))
  (core func $new (canon waitable-set.new))
  (core func $drop (canon waitable-set.drop))
  (core func $poll (canon waitable-set.poll (memory $m)))
  (core func $join (canon waitable.join))
  (core func $pair (canon stream.new $text))
  (core func $read (canon stream.read $text async (memory $small) (realloc $alloc32)))
  (core func $write (canon stream.write $text async (memory $m)))
  (core func $dr (canon stream.drop-readable $text))
  (core func $dw (canon stream.drop-writable $text))
  (core instance $ops
    (export "consume" (func $consume))
    (export "fetch" (func $fetch)) (export "finish" (func $finish))
    (export "echo" (func $echo)) (export "return" (func $return))
    (export "new" (func $new)) (export "drop" (func $drop))
    (export "join" (func $join)) (export "poll" (func $poll))
    (export "pair" (func $pair)) (export "read" (func $read))
    (export "write" (func $write)) (export "dr" (func $dr)) (export "dw" (func $dw)))
  (core module $app
    (import "heap" "m64" (memory $wide i64 1))
    (import "heap" "m32" (memory $small 1))
    (import "ops" "consume" (func $consume (param i32) (result i32)))
    (import "ops" "fetch" (func $fetch (param i64) (result i32)))
    (import "ops" "finish" (func $finish (param i32)))
    (import "ops" "echo" (func $echo (param i64 i64 i64)))
    (import "ops" "return" (func $return (param i64 i64)))
    (import "ops" "new" (func $new (result i32)))
    (import "ops" "drop" (func $drop (param i32)))
    (import "ops" "join" (func $join (param i32 i32)))
    (import "ops" "poll" (func $poll (param i32 i64) (result i32)))
    (import "ops" "pair" (func $pair (result i64)))
    (import "ops" "read" (func $read (param i32 i32 i32) (result i32)))
    (import "ops" "write" (func $write (param i32 i64 i64) (result i64)))
    (import "ops" "dr" (func $dr (param i32)))
    (import "ops" "dw" (func $dw (param i32)))
    (func (export "echo") (param i64 i64) (result i64)
      i64.const 0 local.get 0 i64.store
      i64.const 8 local.get 1 i64.store i64.const 0)
    (func (export "host") (param i64 i64) (result i64)
      local.get 0 local.get 1 i64.const 16 call $echo i64.const 16)
    (func (export "compact") (param i64 i64) (result i64)
      local.get 1 i64.const 0 i64.ge_s if unreachable end
      i64.const 0 local.get 0 i64.store
      i64.const 8 local.get 1 i64.store i64.const 0)
    (func (export "async") (param i64 i64)
      local.get 0 local.get 1 call $return)
    (func (export "indirect") (param i64) (result i64)
      local.get 0 i64.load offset=128)
    (func (export "fetch") (result i64) (local $set i32) (local $task i32)
      i64.const 64 call $fetch i32.const 4 i32.shr_u local.tee $task
      call $new local.tee $set call $join
      local.get $set i64.const 32 call $poll i32.const 1 i32.ne if unreachable end
      local.get $task call $finish local.get $set call $drop i64.const 64)
    (func (export "bad-count")
      call $pair i64.const 32 i64.shr_u i32.wrap_i64
      i64.const 64 i64.const 0x100000001 call $write drop)
    (func (export "bad-length") (result i64)
      i64.const 0 i64.const 0 i64.store
      i64.const 8 i64.const 0x100000000 i64.store i64.const 0)
    (func (export "bad-pointer") (result i64) i64.const 0x100000000)
    (func (export "bad-memory") (result i64)
      i64.const 0 i64.const 0x100000000 i64.store
      i64.const 8 i64.const 1 i64.store i64.const 0)
    (func (export "bad-align") (result i64) i64.const 4)
    (func (export "bad-host") i64.const 0 i64.const 0 i64.const 0x100000010 call $echo)
    (func (export "bad-poll") call $new i64.const 0x100000000 call $poll drop)
    (func (export "transfer") (param i64 i64) (result i32)
      (local $p i64) (local $r i32) (local $w i32) (local $set i32)
      call $pair local.tee $p i32.wrap_i64 local.set $r
      local.get $p i64.const 32 i64.shr_u i32.wrap_i64 local.set $w
      local.get $w local.get 0 local.get 1 call $write i64.const 0xffffffff i64.ne if unreachable end
      local.get $r call $consume
      local.get $w call $new local.tee $set call $join
      local.get $set i64.const 32 call $poll i32.const 3 i32.ne if unreachable end
      local.get $w i32.const 0 call $join local.get $set call $drop
      local.get $w call $dw)
    (func (export "local-transfer") (param i64 i64) (result i32) (local $p i64)
      call $pair local.tee $p i64.const 32 i64.shr_u i32.wrap_i64
      local.get 0 local.get 1 call $write drop
      local.get $p i32.wrap_i64 i32.const 0 i32.const 1 call $read))
  (core instance $i (instantiate $app (with "heap" (instance $h)) (with "ops" (instance $ops))))
  (func (export "text") (param "s" string) (result string)
    (canon lift (core func $i "echo") (memory $m) (realloc $alloc)))
  (func (export "compact") (param "s" string) (result string)
    (canon lift (core func $i "compact") string-encoding=latin1+utf16 (memory $m) (realloc $alloc)))
  (func (export "nested") (param "s" (list (tuple u8 (option string)))) (result (list (tuple u8 (option string))))
    (canon lift (core func $i "echo") (memory $m) (realloc $alloc)))
  (func (export "host") (param "s" string) (result string)
    (canon lift (core func $i "host") (memory $m) (realloc $alloc)))
  (func (export "asynchronous") async (param "s" string) (result string)
    (canon lift (core func $i "async") async (memory $m) (realloc $alloc)))
  (func (export "indirect") (param "data" (tuple u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64 u64)) (result u64)
    (canon lift (core func $i "indirect") (memory $m) (realloc $alloc)))
  (func (export "transfer") (param "messages" (list string)) (result u32)
    (canon lift (core func $i "transfer") (memory $m) (realloc $alloc)))
  (func (export "local-transfer") (param "messages" (list string)) (result u32)
    (canon lift (core func $i "local-transfer") (memory $m) (realloc $alloc)))
  (func (export "bad-alloc") (param "s" string) (result string)
    (canon lift (core func $i "echo") (memory $m) (realloc $bad)))
  (func (export "fetch") (result string) (canon lift (core func $i "fetch") (memory $m)))
  (func (export "bad-count") (canon lift (core func $i "bad-count")))
  (func (export "bad-length") (result string) (canon lift (core func $i "bad-length") (memory $m)))
  (func (export "bad-host") (canon lift (core func $i "bad-host")))
  (func (export "bad-poll") (canon lift (core func $i "bad-poll")))
  (func (export "bad-align") (result string) (canon lift (core func $i "bad-align") (memory $m)))
  (func (export "bad-memory") (result string) (canon lift (core func $i "bad-memory") (memory $m)))
  (func (export "bad-pointer") (result string) (canon lift (core func $i "bad-pointer") (memory $m))))
