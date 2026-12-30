(component
  (type $items (stream u32))
  (type $message (future string))
  (core module $heap (memory (export "mem") 1))
  (core instance $heap (instantiate $heap))
  (alias core export $heap "mem" (core memory $mem))
  (core func $receive (canon stream.read $items (memory $mem)))
  (core func $await (canon future.read $message gc))
  (core func $drop-s (canon stream.drop-readable $items))
  (core func $drop-f (canon future.drop-readable $message))
  (core func $return (canon task.return (result u32)))
  (core func $return-text (canon task.return (result string) gc))
  (core module $app
    (type $text (array i8))
    (type $cell (struct (field (mut (ref null $text)))))
    (import "" "mem" (memory 1))
    (import "" "receive" (func $receive (param i32 i32 i32) (result i32)))
    (import "" "await" (func $await (param i32 (ref $cell)) (result i32)))
    (import "" "drop-s" (func $drop-s (param i32)))
    (import "" "drop-f" (func $drop-f (param i32)))
    (import "" "return" (func $return (param i32)))
    (import "" "return-text" (func $return-text (param (ref $text))))
    (func (export "sum") (param i32) (local $status i32)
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
    (export "receive" (func $receive)) (export "await" (func $await))
    (export "drop-s" (func $drop-s)) (export "drop-f" (func $drop-f))
    (export "return" (func $return)) (export "return-text" (func $return-text))))))
  (func (export "sum") async (param "items" $items) (result u32)
    (canon lift (core func $app "sum") async))
  (func (export "text") async (param "message" $message) (result string)
    (canon lift (core func $app "text") async gc)))
