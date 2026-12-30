(component
  (import "fetch" (func $fetch async (param "n" u32) (result string)))
  (import "wake" (func $wake async))
  (core type $text (array i8))
  (core type $cell (struct (field (mut (ref null $text)))))
  (core type $get (func (param i32 (ref null $cell)) (result i32)))
  (core type $ping (func (result i32)))
  (core func $fetch (canon lower (func $fetch) async gc (core-type $get)))
  (core func $wake (canon lower (func $wake) async gc (core-type $ping)))
  (core module $mem (memory (export "memory") 1))
  (core instance $mem (instantiate $mem))
  (alias core export $mem "memory" (core memory $mem))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $wait (canon waitable-set.wait (memory $mem)))
  (core func $drop (canon waitable-set.drop))
  (core func $finish (canon subtask.drop))
  (core func $cancel (canon subtask.cancel))
  (core instance $host
    (export "fetch" (func $fetch)) (export "wake" (func $wake))
    (export "new" (func $new)) (export "join" (func $join)) (export "wait" (func $wait))
    (export "drop" (func $drop)) (export "finish" (func $finish))
    (export "cancel" (func $cancel)))
  (core module $app
    (type $text (array i8))
    (type $cell (struct (field (mut (ref null $text)))))
    (import "" "fetch" (func $fetch (param i32 (ref null $cell)) (result i32)))
    (import "" "wake" (func $wake (result i32)))
    (import "" "new" (func $new (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "wait" (func $wait (param i32 i32) (result i32)))
    (import "" "drop" (func $drop (param i32)))
    (import "" "finish" (func $finish (param i32)))
    (import "" "cancel" (func $cancel (param i32) (result i32)))
    (global $task (mut i32) (i32.const 0))
    (func (export "fetch") (param i32) (result (ref null $text))
      (local $cell (ref null $cell)) (local $id i32) (local $set i32)
      local.get 0 struct.new_default $cell local.tee $cell call $fetch
      local.tee $id i32.const 2 i32.ne
      if
        local.get $id i32.const 4 i32.shr_u local.tee $id
        call $new local.tee $set call $join
        local.get $set i32.const 0 call $wait i32.const 1 i32.ne if unreachable end
        local.get $id call $finish local.get $set call $drop
      end
      local.get $cell struct.get $cell 0)
    (func (export "parallel") (result (ref null $text)) (local $a (ref null $cell))
      (local $b (ref null $cell)) (local $id1 i32) (local $id2 i32) (local $set i32)
      i32.const 1 struct.new_default $cell local.tee $a call $fetch i32.const 4 i32.shr_u local.set $id1
      i32.const 9 struct.new_default $cell local.tee $b call $fetch i32.const 4 i32.shr_u local.set $id2
      call $new local.set $set
      local.get $id1 local.get $set call $join local.get $id2 local.get $set call $join
      local.get $set i32.const 0 call $wait drop
      local.get $b struct.get $cell 0 ref.is_null if unreachable end
      local.get $a struct.get $cell 0 ref.is_null i32.eqz if unreachable end
      local.get $set i32.const 0 call $wait drop
      local.get $id1 call $finish local.get $id2 call $finish local.get $set call $drop
      local.get $a struct.get $cell 0)
    (func (export "start") i32.const 77 struct.new_default $cell call $fetch
      i32.const 4 i32.shr_u global.set $task)
    (func (export "cancel") (result i32) global.get $task call $cancel global.get $task call $finish)
    (func (export "bad") i32.const 0 ref.null $cell call $fetch drop)
    (func (export "wake") (result i32) call $wake))
  (core instance $i (instantiate $app (with "" (instance $host))))
  (func (export "fetch") (param "n" u32) (result string) (canon lift (core func $i "fetch") gc))
  (func (export "parallel") (result string) (canon lift (core func $i "parallel") gc))
  (func (export "start") (canon lift (core func $i "start")))
  (func (export "cancel") (result u32) (canon lift (core func $i "cancel")))
  (func (export "wake") (result u32) (canon lift (core func $i "wake")))
  (func (export "bad") (canon lift (core func $i "bad"))))
