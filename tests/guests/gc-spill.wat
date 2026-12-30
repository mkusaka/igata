(component
  (import "sum" (func $sum async
    (param "a" u8) (param "b" u16) (param "c" u32) (param "d" u64) (param "e" string)
    (result u32)))
  (core type $text (array i8))
  (core type $args (struct (field i8 i16 i32 i64 (ref null $text))))
  (core type $dst (struct (field (mut i32))))
  (core type $sig (func (param (ref (exact $args)) (ref (exact $dst))) (result i32)))
  (core func $sum (canon lower (func $sum) async gc (core-type $sig)))
  (core type $ret (func (param i32)))
  (core func $ret (canon task.return (result u32) gc (core-type $ret)))
  (core instance $api (export "sum" (func $sum)) (export "ret" (func $ret)))
  (core module $app
    (type $text (array i8))
    (type $args (struct (field i8 i16 i32 i64 (ref null $text))))
    (type $dst (struct (field (mut i32))))
    (type $input (struct (field i8 i16 i32 i64 (ref null $text)
      i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32)))
    (import "" "sum" (func $sum (param (ref (exact $args)) (ref (exact $dst))) (result i32)))
    (import "" "ret" (func $ret (param i32)))
    (func (export "run") (param (ref (exact $input))) (local $cell (ref (exact $dst)))
      local.get 0 struct.get_u $input 0 local.get 0 struct.get_u $input 1
      local.get 0 struct.get $input 2 local.get 0 struct.get $input 3
      local.get 0 struct.get $input 4 struct.new $args
      struct.new_default $dst local.tee $cell call $sum
      i32.const 2 i32.ne if unreachable end
      local.get $cell struct.get $dst 0 local.get 0 struct.get $input 16 i32.add call $ret))
  (core instance $i (instantiate $app (with "" (instance $api))))
  (func (export "run") async
    (param "a" u8) (param "b" u16) (param "c" u32) (param "d" u64) (param "e" string)
    (param "f" u32) (param "g" u32) (param "h" u32) (param "i" u32) (param "j" u32)
    (param "k" u32) (param "l" u32) (param "m" u32) (param "n" u32) (param "o" u32)
    (param "p" u32) (param "q" u32) (result u32)
    (canon lift (core func $i "run") async gc)))
