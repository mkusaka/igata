(component
  (component $port
    (type $number (future u32))
    (type $packet (future (tuple $number error-context)))
    (type $r (resource (rep i32)))
    (type $owned (future (own $r)))
    (component $receiver
      (import "item" (type $r (sub resource)))
      (type $owned (future (own $r)))
      (core module $heap (memory (export "m") 1))
      (core instance $heap (instantiate $heap))
      (alias core export $heap "m" (core memory $m))
      (core func $read (canon future.read $owned async (memory $m)))
      (core func $close (canon future.drop-readable $owned))
      (core instance $ops
        (export "read" (func $read)) (export "close" (func $close)))
      (core module $receive
        (import "heap" "m" (memory 1))
        (import "ops" "read" (func $read (param i32 i32) (result i32)))
        (import "ops" "close" (func $close (param i32)))
        (func (export "receive") (param i32) (result i32)
          local.get 0 i32.const 0 call $read if unreachable end
          local.get 0 call $close i32.const 0 i32.load))
      (core instance $i (instantiate $receive (with "heap" (instance $heap)) (with "ops" (instance $ops))))
      (func (export "receive") (param "input" $owned) (result (own $r))
        (canon lift (core func $i "receive"))))
    (instance $receiver (instantiate $receiver (with "item" (type $r))))
    (alias export $receiver "receive" (func $receive))
    (core func $receive (canon lower (func $receive)))
    (core module $memory
      (memory (export "m") 1)
      (data (i32.const 96) "payload"))
    (core instance $memory (instantiate $memory))
    (alias core export $memory "m" (core memory $m))
    (core func $error (canon error-context.new (memory $m)))
    (core func $clear (canon error-context.drop))
    (core func $set (canon waitable-set.new))
    (core func $join (canon waitable.join))
    (core func $poll (canon waitable-set.poll (memory $m)))
    (core func $drop (canon waitable-set.drop))
    (core func $make (canon resource.new $r))
    (core func $rep (canon resource.rep $r))
    (core func $release (canon resource.drop $r))
    (core func $packet-new (canon future.new $packet))
    (core func $packet-read (canon future.read $packet async (memory $m)))
    (core func $packet-write (canon future.write $packet async (memory $m)))
    (core func $packet-close (canon future.drop-readable $packet))
    (core func $packet-finish (canon future.drop-writable $packet))
    (core func $number-new (canon future.new $number))
    (core func $number-read (canon future.read $number async (memory $m)))
    (core func $number-write (canon future.write $number async (memory $m)))
    (core func $number-close (canon future.drop-readable $number))
    (core func $number-finish (canon future.drop-writable $number))
    (core func $owned-new (canon future.new $owned))
    (core func $owned-read (canon future.read $owned async (memory $m)))
    (core func $owned-write (canon future.write $owned async (memory $m)))
    (core func $owned-close (canon future.drop-readable $owned))
    (core func $owned-finish (canon future.drop-writable $owned))
    (core instance $env
      (export "m" (memory $m))
      (export "error" (func $error))
      (export "clear" (func $clear))
      (export "set" (func $set))
      (export "join" (func $join))
      (export "poll" (func $poll))
      (export "drop" (func $drop))
      (export "make" (func $make))
      (export "rep" (func $rep))
      (export "release" (func $release))
      (export "packet-new" (func $packet-new))
      (export "packet-read" (func $packet-read))
      (export "packet-write" (func $packet-write))
      (export "packet-close" (func $packet-close))
      (export "packet-finish" (func $packet-finish))
      (export "number-new" (func $number-new))
      (export "number-read" (func $number-read))
      (export "number-write" (func $number-write))
      (export "number-close" (func $number-close))
      (export "number-finish" (func $number-finish))
      (export "receive" (func $receive))
      (export "owned-new" (func $owned-new))
      (export "owned-read" (func $owned-read))
      (export "owned-write" (func $owned-write))
      (export "owned-close" (func $owned-close))
      (export "owned-finish" (func $owned-finish))
    )
    (core module $work
      (import "env" "m" (memory 1))
      (import "env" "error" (func $error (param i32 i32) (result i32)))
      (import "env" "clear" (func $clear (param i32)))
      (import "env" "set" (func $set (result i32)))
      (import "env" "join" (func $join (param i32 i32)))
      (import "env" "poll" (func $poll (param i32 i32) (result i32)))
      (import "env" "drop" (func $drop (param i32)))
      (import "env" "make" (func $make (param i32) (result i32)))
      (import "env" "rep" (func $rep (param i32) (result i32)))
      (import "env" "release" (func $release (param i32)))
      (import "env" "packet-new" (func $packet-new (result i64)))
      (import "env" "packet-read" (func $packet-read (param i32 i32) (result i32)))
      (import "env" "packet-write" (func $packet-write (param i32 i32) (result i32)))
      (import "env" "packet-close" (func $packet-close (param i32)))
      (import "env" "packet-finish" (func $packet-finish (param i32)))
      (import "env" "number-new" (func $number-new (result i64)))
      (import "env" "number-read" (func $number-read (param i32 i32) (result i32)))
      (import "env" "number-write" (func $number-write (param i32 i32) (result i32)))
      (import "env" "number-close" (func $number-close (param i32)))
      (import "env" "number-finish" (func $number-finish (param i32)))
      (import "env" "receive" (func $receive (param i32) (result i32)))
      (import "env" "owned-new" (func $owned-new (result i64)))
      (import "env" "owned-read" (func $owned-read (param i32 i32) (result i32)))
      (import "env" "owned-write" (func $owned-write (param i32 i32) (result i32)))
      (import "env" "owned-close" (func $owned-close (param i32)))
      (import "env" "owned-finish" (func $owned-finish (param i32)))
      (global $pw (mut i32) (i32.const 0))
      (global $nw (mut i32) (i32.const 0))
      (func $wait (param i32) (local i32)
        local.get 0 call $set local.tee 1 call $join
        local.get 1 i32.const 64 call $poll i32.const 5 i32.ne if unreachable end
        local.get 0 i32.const 0 call $join local.get 1 call $drop)
      (func (export "open") (param i32) (result i32) (local i64)
        call $number-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64 global.set $nw
        i32.const 0 local.get 0 i32.store
        global.get $nw i32.const 0 call $number-write i32.const -1 i32.ne if unreachable end
        i32.const 8 local.get 1 i32.wrap_i64 i32.store
        i32.const 12 i32.const 96 i32.const 7 call $error i32.store
        call $packet-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64 global.set $pw
        global.get $pw i32.const 8 call $packet-write i32.const -1 i32.ne if unreachable end
        local.get 1 i32.wrap_i64)
      (func (export "close")
        global.get $pw call $wait global.get $pw call $packet-finish
        global.get $nw call $wait global.get $nw call $number-finish)
      (func (export "read") (param i32) (result i32) (local i32)
        local.get 0 i32.const 24 call $packet-read if unreachable end
        local.get 0 call $packet-close
        i32.const 28 i32.load call $clear
        i32.const 24 i32.load local.tee 1 i32.const 32 call $number-read if unreachable end
        local.get 1 call $number-close i32.const 32 i32.load)
      (func (export "resource") (param i32) (result i32) (local i64 i32 i32)
        i32.const 40 local.get 0 call $make i32.store
        call $owned-new local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64 local.tee 2
        i32.const 40 call $owned-write i32.const -1 i32.ne if unreachable end
        local.get 1 i32.wrap_i64 call $receive local.set 3
        local.get 2 call $wait local.get 2 call $owned-finish
        local.get 3 i32.const 40 i32.load i32.eq if unreachable end
        local.get 3 call $rep local.get 3 call $release)
      (func (export "local") (result i32) (local i64)
        i32.const 40 i32.const 4 call $make i32.store
        call $owned-new local.tee 0 i64.const 32 i64.shr_u i32.wrap_i64
        i32.const 40 call $owned-write drop
        local.get 0 i32.wrap_i64 i32.const 48 call $owned-read if unreachable end
        i32.const 48 i32.load call $rep))
    (core instance $i (instantiate $work (with "env" (instance $env))))
    (func (export "local") (result u32) (canon lift (core func $i "local")))
    (func (export "open") (param "n" u32) (result $packet) (canon lift (core func $i "open")))
    (func (export "read") (param "packet" $packet) (result u32) (canon lift (core func $i "read")))
    (func (export "close") (canon lift (core func $i "close")))
    (func (export "resource") (param "n" u32) (result u32) (canon lift (core func $i "resource"))))
  (instance $a (instantiate $port))
  (instance $b (instantiate $port))
  (export "a" (instance $a))
  (export "b" (instance $b)))
