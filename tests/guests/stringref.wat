(module
  (global $before i32 (i32.const 99))
  (global $s stringref (string.const "🦀B"))
  (global $copy stringref (global.get $s))
  (global $mut (mut stringref) string.const "A")
  (func (export "globals") (result i32 i32 i32)
    global.get $before
    global.get $copy string.measure_wtf16
    global.get $mut string.measure_utf8
    global.get $copy global.set $mut)
  (memory $m 1)
  (type $bytes (array (mut i8)))
  (func (export "length") (result i32 i32 i32) (local $s stringref)
    (local.set $s (string.concat (string.const "A") (string.const "🦀B")))
    local.get $s string.measure_wtf16
    local.get $s string.measure_utf8
    local.get $s string.as_wtf8 i32.const 1 i32.const 3 stringview_wtf8.advance)
  (func (export "iter") (result i32 i32 i32 i32) (local $v stringview_iter)
    string.const "A🦀B" string.as_iter local.set $v
    local.get $v i32.const 1 stringview_iter.advance
    local.get $v stringview_iter.next
    local.get $v i32.const 1 stringview_iter.rewind
    local.get $v i32.const 1 stringview_iter.slice string.const "🦀" string.eq)
  (func (export "bytes") (param i32) (result i32 i32 i32)
    string.const "A🦀B" string.as_wtf8 local.get 0 i32.const 1 i32.const 4 stringview_wtf8.encode_utf8 $m
    local.get 0 i32.const 4 string.new_utf8 $m string.const "🦀" string.eq)
  (func (export "isolated") (result i32 i32 i32 i32) (local $s stringref)
    string.const "🦀" string.as_wtf16 i32.const 0 i32.const 1 stringview_wtf16.slice local.set $s
    local.get $s string.measure_utf8 local.get $s string.is_usv_sequence
    local.get $s i32.const 0 string.encode_wtf8
    i32.const 0 i32.const 3 string.new_wtf8 local.get $s string.eq)
  (func (export "arrays") (result i32 i32) (local $a (ref $bytes))
    i32.const 20 array.new_default $bytes local.set $a
    string.const "🦀" local.get $a i32.const 2 string.encode_utf8_array
    local.get $a i32.const 2 i32.const 6 string.new_utf8_array string.const "🦀" string.eq))
