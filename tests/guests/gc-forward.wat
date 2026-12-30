(component
  (type $stream (stream u8))
  (type $future (future string))
  (core func $sn (canon stream.new $stream))
  (core func $fn (canon future.new $future))
  (core func $write (canon stream.write $stream async gc))
  (core func $sf (canon stream.forward $stream))
  (core func $ff (canon future.forward $future))
  (core instance $ops
    (export "write" (func $write))
    (export "sn" (func $sn)) (export "fn" (func $fn))
    (export "sf" (func $sf)) (export "ff" (func $ff)))
  (core module $source
    (type $bytes (array i8))
    (import "" "write" (func $write (param i32 (ref $bytes) i32 i32) (result i32)))
    (import "" "sn" (func $sn (result i64)))
    (import "" "fn" (func $fn (result i64)))
    (import "" "sf" (func $sf (param i32 i32)))
    (import "" "ff" (func $ff (param i32 i32)))
    (global $writer (mut i32) i32.const 0)
    (func $pair (param i64) (result i32)
      local.get 0 i64.const 32 i64.shr_u i32.wrap_i64 global.set $writer
      local.get 0 i32.wrap_i64)
    (func (export "stream") (result i32) call $sn call $pair)
    (func (export "future") (result i32) call $fn call $pair)
    (func (export "prefix")
      global.get $writer i32.const 4 array.new_fixed $bytes 1 i32.const 0 i32.const 1
      call $write i32.const 16 i32.ne if unreachable end)
    (func (export "send") (param i32) local.get 0 global.get $writer call $sf)
    (func (export "resolve") (param i32) local.get 0 global.get $writer call $ff))
  (core instance $i (instantiate $source (with "" (instance $ops))))
  (func (export "prefix") (canon lift (core func $i "prefix") gc))
  (func (export "open") (result $stream) (canon lift (core func $i "stream") gc))
  (func (export "promise") (result $future) (canon lift (core func $i "future") gc))
  (func (export "send") (param "s" $stream) (canon lift (core func $i "send") gc))
  (func (export "resolve") (param "f" $future) (canon lift (core func $i "resolve") gc))
  (component $sink
    (type $stream (stream u8))
    (type $future (future string))
    (core func $sr (canon stream.read $stream async gc))
    (core func $fr (canon future.read $future async gc string-encoding=utf16))
    (core func $sc (canon stream.cancel-read $stream async))
    (core func $fc (canon future.cancel-read $future async))
    (core func $sd (canon stream.drop-readable $stream))
    (core func $fd (canon future.drop-readable $future))
    (core func $set (canon waitable-set.new))
    (core func $join (canon waitable.join))
    (core func $poll (canon waitable-set.poll gc))
    (core func $dispose (canon waitable-set.drop))
    (core instance $ops
      (export "sr" (func $sr)) (export "fr" (func $fr))
      (export "sc" (func $sc)) (export "fc" (func $fc))
      (export "sd" (func $sd)) (export "fd" (func $fd))
      (export "set" (func $set)) (export "join" (func $join))
      (export "poll" (func $poll)) (export "dispose" (func $dispose)))
    (core module $m
      (type $bytes (array (mut i8)))
      (type $text (array i16))
      (type $cell (struct (field (mut (ref null $text)))))
      (import "" "sr" (func $sr (param i32 (ref $bytes) i32 i32) (result i32)))
      (import "" "fr" (func $fr (param i32 (ref $cell)) (result i32)))
      (import "" "sc" (func $sc (param i32) (result i32)))
      (import "" "fc" (func $fc (param i32) (result i32)))
      (import "" "sd" (func $sd (param i32)))
      (import "" "fd" (func $fd (param i32)))
      (import "" "set" (func $set (result i32)))
      (import "" "join" (func $join (param i32 i32)))
      (import "" "poll" (func $poll (param i32) (result i32 i32 i32)))
      (import "" "dispose" (func $dispose (param i32)))
      (global $reader (mut i32) i32.const 0)
      (global $cell (mut (ref null $cell)) ref.null $cell)
      (global $bytes (mut (ref null $bytes)) ref.null $bytes)
      (func (export "stream") (param i32)
        local.get 0 global.set $reader i32.const 3 array.new_default $bytes global.set $bytes
        local.get 0 global.get $bytes ref.as_non_null i32.const 0 i32.const 2 call $sr
        i32.const -1 i32.ne if unreachable end)
      (func (export "future") (param i32)
        local.get 0 global.set $reader struct.new_default $cell global.set $cell
        local.get 0 global.get $cell ref.as_non_null call $fr i32.const -1 i32.ne if unreachable end)
      (func $event (param i32 i32) (local i32)
        global.get $reader call $set local.tee 2 call $join
        local.get 2 call $poll
        local.get 1 i32.ne if unreachable end
        global.get $reader i32.ne if unreachable end
        local.get 0 i32.ne if unreachable end
        global.get $reader i32.const 0 call $join local.get 2 call $dispose)
      (func (export "bytes") (result (ref $bytes))
        i32.const 2 i32.const 32 call $event
        global.get $reader global.get $bytes ref.as_non_null i32.const 2 i32.const 1 call $sr
        i32.const 16 i32.ne if unreachable end
        global.get $reader global.get $bytes ref.as_non_null i32.const 0 i32.const 1 call $sr
        i32.const 1 i32.ne if unreachable end
        global.get $reader call $sd global.get $bytes ref.as_non_null)
      (func (export "cancel-stream") (result i32)
        global.get $reader call $sc global.get $reader call $sd)
      (func (export "cancel-future") (result i32)
        global.get $reader call $fc global.get $reader call $fd)
      (func (export "partial") (result i32)
        i32.const 2 i32.const 17 call $event global.get $reader call $sd
        global.get $bytes i32.const 0 array.get_u $bytes)
      (func (export "empty") i32.const 2 i32.const 1 call $event global.get $reader call $sd)
      (func (export "text") (result (ref $text))
        i32.const 4 i32.const 0 call $event global.get $reader call $fd
        global.get $cell struct.get $cell 0 ref.as_non_null))
    (core instance $i (instantiate $m (with "" (instance $ops))))
    (func (export "stream") (param "s" $stream) (canon lift (core func $i "stream") gc))
    (func (export "future") (param "f" $future) (canon lift (core func $i "future") gc))
    (func (export "bytes") (result (list u8)) (canon lift (core func $i "bytes") gc))
    (func (export "cancel-stream") (result u32) (canon lift (core func $i "cancel-stream") gc))
    (func (export "cancel-future") (result u32) (canon lift (core func $i "cancel-future") gc))
    (func (export "partial") (result u32) (canon lift (core func $i "partial") gc))
    (func (export "empty") (canon lift (core func $i "empty") gc))
    (func (export "text") (result string) (canon lift (core func $i "text") gc string-encoding=utf16)))
  (instance $sink (instantiate $sink))
  (export "sink" (instance $sink)))
