(component
  (type $m (map string (list u16)))
  (type $r (tuple $m u8 u8 u8 u8 u8 u8 u8 u8 u8 u8 u8 u8 u8 u8 u8 u8))
  (import "exchange" (func $exchange async
    (param "x" $m) (param "a" u8) (param "b" u16) (param "c" u32) (param "d" u64)
    (result $r)))
  (core func $exchange (canon lower (func $exchange) async gc string-encoding=latin1+utf16))
  (core func $done (canon task.return (result $r) gc string-encoding=latin1+utf16))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $wait (canon waitable-set.wait gc))
  (core func $drop (canon waitable-set.drop))
  (core func $finish (canon subtask.drop))
  (core module $m
    (type $list (array i16))
    (type $pair (struct (field (ref array) (ref $list))))
    (type $rows (array (ref $pair)))
    (type $args (struct (field (ref $rows) i8 i16 i32 i64)))
    (type $reply (struct (field (ref $rows) i8 i8 i8 i8 i8 i8 i8 i8 i8 i8 i8 i8 i8 i8 i8 i8)))
    (type $cell (struct (field (mut (ref null $reply)))))
    (import "" "exchange" (func $exchange (param (ref $args) (ref $cell)) (result i32)))
    (import "" "done" (func $done (param (ref $reply))))
    (import "" "new" (func $new (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "wait" (func $wait (param i32) (result i32 i32 i32)))
    (import "" "drop" (func $drop (param i32)))
    (import "" "finish" (func $finish (param i32)))
    (func (export "run") (param (ref $rows)) (local (ref $cell)) (local $id i32) (local $set i32)
      local.get 0 i32.const 255 i32.const 65535 i32.const -1 i64.const -1 struct.new $args
      struct.new_default $cell local.tee 1 call $exchange
      i32.const 4 i32.shr_u local.tee $id call $new local.tee $set call $join
      local.get $set call $wait
      i32.const 2 i32.ne if unreachable end
      local.get $id i32.ne if unreachable end
      i32.const 1 i32.ne if unreachable end
      local.get $id call $finish local.get $set call $drop
      local.get 1 struct.get $cell 0 ref.as_non_null call $done))
  (core instance $m (instantiate $m (with "" (instance
    (export "exchange" (func $exchange)) (export "done" (func $done))
    (export "new" (func $new)) (export "join" (func $join)) (export "wait" (func $wait))
    (export "drop" (func $drop)) (export "finish" (func $finish))))))
  (func (export "run") async (param "x" $m) (result $r)
    (canon lift (core func $m "run") async gc string-encoding=latin1+utf16)))
