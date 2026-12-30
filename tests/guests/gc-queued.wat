(component
  (component $child
    (core type $ret (func (param i32)))
    (core func $ret (canon task.return (result u32) gc (core-type $ret)))
    (core func $hold (canon backpressure.inc))
    (core func $open (canon backpressure.dec))
    (core instance $ops
      (export "ret" (func $ret))
      (export "hold" (func $hold)) (export "open" (func $open)))
    (core module $lib
      (type $bytes (array i8))
      (import "" "ret" (func $ret (param i32)))
      (import "" "hold" (func $hold))
      (import "" "open" (func $open))
      (func (export "hold") call $hold)
      (func (export "open") call $open)
      (func (export "read") (param (ref null $bytes))
        local.get 0 i32.const 0 array.get_u $bytes call $ret))
    (core instance $i (instantiate $lib (with "" (instance $ops))))
    (func (export "hold") (canon lift (core func $i "hold")))
    (func (export "open") (canon lift (core func $i "open")))
    (func (export "read") async (param "value" (list u8)) (result u32)
      (canon lift (core func $i "read") async gc)))
  (instance $c (instantiate $child))
  (alias export $c "hold" (func $hold))
  (alias export $c "open" (func $open))
  (export "hold" (func $hold))
  (export "open" (func $open))
  (core type $bytes (array i8))
  (core type $cell (struct (field (mut i32))))
  (core type $read (func (param (ref null $bytes) (ref $cell)) (result i32)))
  (core func $read (canon lower (func $c "read") async gc (core-type $read)))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $wait (canon waitable-set.wait gc))
  (core func $drop (canon waitable-set.drop))
  (core func $finish (canon subtask.drop))
  (core instance $env
    (export "read" (func $read)) (export "new" (func $new)) (export "drop" (func $drop))
    (export "join" (func $join)) (export "wait" (func $wait)) (export "finish" (func $finish)))
  (core module $app
    (type $bytes (array i8))
    (type $cell (struct (field (mut i32))))
    (import "" "read" (func $read (param (ref null $bytes) (ref $cell)) (result i32)))
    (import "" "new" (func $new (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "drop" (func $drop (param i32)))
    (import "" "wait" (func $wait (param i32) (result i32 i32 i32)))
    (import "" "finish" (func $finish (param i32)))
    (global $cell (mut (ref null $cell)) ref.null $cell)
    (global $id (mut i32) i32.const 0)
    (func (export "queue") (param i32)
      local.get 0 array.new_fixed $bytes 1
      struct.new_default $cell global.set $cell
      global.get $cell ref.as_non_null call $read
      local.tee 0 i32.const 15 i32.and if unreachable end
      local.get 0 i32.const 4 i32.shr_u global.set $id)
    (func (export "finish") (result i32) (local $set i32)
      global.get $id call $new local.tee $set call $join
      local.get $set call $wait
      i32.const 2 i32.ne if unreachable end
      global.get $id i32.ne if unreachable end
      i32.const 1 i32.ne if unreachable end
      global.get $id call $finish local.get $set call $drop
      global.get $cell struct.get $cell 0))
  (core instance $app (instantiate $app (with "" (instance $env))))
  (func (export "queue") (param "n" u32) (canon lift (core func $app "queue")))
  (func (export "finish") (result u32) (canon lift (core func $app "finish"))))
