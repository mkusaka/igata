(component
  (import "fetch" (func $fetch async (param "n" u32) (result string)))
  (import "echo" (func $echo (param "v" (option u32)) (result (option u32))))
  (type $messages (future string))
  (type $numbers (stream u8))
  (core func $fetch (canon lower (func $fetch) async gc))
  (core func $echo (canon lower (func $echo) gc))
  (core func $finish (canon task.return (result string) gc))
  (core func $new (canon error-context.new gc))
  (core func $get (canon error-context.debug-message gc))
  (core func $drop (canon error-context.drop gc))
  (core func $read (canon future.read $messages async gc))
  (core func $stream (canon stream.new $numbers))
  (core func $pull (canon stream.read $numbers async gc))
  (core func $send (canon stream.write $numbers async gc))
  (component $writer
    (type $messages (future string))
    (core func $future (canon future.new $messages))
    (core func $write (canon future.write $messages async gc))
    (core module $m
      (type $text (array i8))
      (import "" "future" (func $future (result i64)))
      (import "" "write" (func $write (param i32 (ref $text)) (result i32)))
      (func (export "start") (param (ref $text)) (result i32) (local i64)
        call $future local.tee 1 i64.const 32 i64.shr_u i32.wrap_i64 local.get 0
        call $write i32.const -1 i32.ne if unreachable end local.get 1 i32.wrap_i64))
    (core instance $i (instantiate $m (with "" (instance
      (export "future" (func $future)) (export "write" (func $write))))))
    (func (export "start") (param "s" string) (result $messages)
      (canon lift (core func $i "start") gc)))
  (instance $writer (instantiate $writer))
  (alias export $writer "start" (func $start))
  (core func $start (canon lower (func $start) gc))
  (core instance $env
    (export "start" (func $start))
    (export "fetch" (func $fetch)) (export "echo" (func $echo)) (export "finish" (func $finish))
    (export "new" (func $new)) (export "get" (func $get)) (export "drop" (func $drop))
    (export "read" (func $read))
    (export "stream" (func $stream)) (export "pull" (func $pull)) (export "send" (func $send)))
  (core module $m
    (type $text (array i8))
    (type $bytes (array (mut i8)))
    (type $cell (struct (field (mut (ref null $text)))))
    (rec
      (type $option (sub (struct (field i8))))
      (type $none (sub final $option (struct (field i8))))
      (type $some (sub final $option (struct (field i8 i32)))))
    (import "" "start" (func $start (param (ref $text)) (result i32)))
    (import "" "fetch" (func $fetch (param i32 (ref $cell)) (result i32)))
    (import "" "echo" (func $echo (param (ref $option)) (result (ref $option))))
    (import "" "finish" (func $finish (param (ref $text))))
    (import "" "new" (func $new (param (ref $text)) (result (ref extern))))
    (import "" "get" (func $get (param (ref extern)) (result (ref $text))))
    (import "" "drop" (func $drop (param (ref extern))))
    (import "" "read" (func $read (param i32 (ref $cell)) (result i32)))
    (import "" "stream" (func $stream (result i64)))
    (import "" "pull" (func $pull (param i32 (ref $bytes) i32 i32) (result i32)))
    (import "" "send" (func $send (param i32 (ref $text) i32 i32) (result i32)))
    (func (export "run") (param i32) (local $cell (ref $cell)) (local $err (ref extern))
      local.get 0 struct.new_default $cell local.tee $cell call $fetch
      i32.const 2 i32.ne if unreachable end
      local.get $cell struct.get $cell 0 ref.as_non_null call $start
      struct.new_default $cell local.tee $cell call $read
      if unreachable end
      local.get $cell struct.get $cell 0 ref.as_non_null call $new local.tee $err call $get
      local.get $err call $drop call $finish)
    (func (export "maybe") (param (ref $option)) (result (ref $option)) local.get 0 call $echo)
    (func (export "byte") (param i32) (result i32) (local $pair i64) (local $dst (ref $bytes))
      call $stream local.tee $pair i64.const 32 i64.shr_u i32.wrap_i64
      local.get 0 array.new_fixed $text 1 i32.const 0 i32.const 1 call $send
      i32.const -1 i32.ne if unreachable end
      local.get $pair i32.wrap_i64 i32.const 1 array.new_default $bytes local.tee $dst
      i32.const 0 i32.const 1 call $pull i32.const 16 i32.ne if unreachable end
      local.get $dst i32.const 0 array.get_u $bytes))
  (core instance $i (instantiate $m (with "" (instance $env))))
  (core rec
    (type $tag (sub (struct (field i8))))
    (type $absent (sub final $tag (struct (field i8))))
    (type $present (sub final $tag (struct (field i8 i32)))))
  (core type $identity (func (param (ref $tag)) (result (ref $tag))))
  (core func $direct (canon lower (func $echo) gc (core-type $identity)))
  (func (export "direct") (param "v" (option u32)) (result (option u32))
    (canon lift (core func $direct) gc))
  (func (export "run") async (param "n" u32) (result string)
    (canon lift (core func $i "run") async gc))
  (func (export "maybe") (param "v" (option u32)) (result (option u32))
    (canon lift (core func $i "maybe") gc))
  (func (export "byte") (param "n" u8) (result u8)
    (canon lift (core func $i "byte") gc)))
