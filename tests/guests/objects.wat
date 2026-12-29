(module
  (type $box (struct (field (mut i8)) (field (mut i16)) (field (mut anyref))))
  (type $words (array (mut i16)))
  (type $root (sub (struct)))
  (type $mid (sub $root (struct (field i32))))
  (type $leaf (sub $mid (struct (field i32) (field i64))))
  (type $sibling (sub $root (struct (field i64))))
  (type $alias (sub (struct)))
  (func (export "subtypes") (result i32 i32 i32 i32 i32)
    struct.new_default $leaf ref.test (ref $alias)
    struct.new_default $leaf ref.cast (ref $root) ref.test (ref $mid)
    struct.new_default $leaf ref.test (ref $sibling)
    struct.new_default $mid ref.test (ref $leaf)
    struct.new_default $sibling ref.test (ref $sibling))
  (global $nested (ref $box)
    (struct.new $box (i32.const 0xff) (i32.const 0x8000) (ref.i31 (i32.const 91))))
  (global $fixed (ref $words)
    (array.new_fixed $words 3 (i32.const 0) (i32.const 23) (i32.const 52)))
  (global $converted anyref
    (any.convert_extern (extern.convert_any (ref.i31 (i32.const 81)))))
  (func (export "extern") (param externref) (result i32 externref i32)
    global.get $converted ref.cast (ref i31) i31.get_u
    local.get 0 any.convert_extern extern.convert_any
    local.get 0 any.convert_extern ref.test (ref eq))
  (func (export "initialized") (result i32 i32)
    global.get $nested struct.get $box 2 ref.cast (ref i31) i31.get_u
    global.get $fixed i32.const 2 array.get_s $words)
  (func (export "packed") (param i32 i32) (result i32 i32 i32)
    (local $value (ref $box))
    local.get 0 local.get 1 ref.null any struct.new $box local.set $value
    local.get $value struct.get_s $box 0
    local.get $value struct.get_u $box 1
    local.get $value struct.get $box 2 ref.is_null)
  (func (export "roundtrip") (param i32) (result i32)
    (local $value (ref $box))
    struct.new_default $box local.set $value
    local.get $value local.get 0 ref.i31 struct.set $box 2
    local.get $value struct.get $box 2 ref.cast (ref i31) i31.get_s)
  (func (export "typed") (result i32 i32)
    struct.new_default $box ref.test (ref $box)
    struct.new_default $box ref.test (ref array))
  (func (export "array") (param $i i32) (result i32)
    (local $a (ref $words))
    i32.const 1 i32.const 2 i32.const 3 i32.const 4 array.new_fixed $words 4 local.set $a
    local.get $a i32.const 1 local.get $a i32.const 0 i32.const 3 array.copy $words $words
    local.get $a i32.const 2 i32.const 65535 i32.const 1 array.fill $words
    local.get $a local.get $i array.get_s $words)
  (func (export "null") (result i32) ref.null $words array.len)
  (func (export "limit") (param i32) (result i32)
    local.get 0 array.new_default $words array.len)
  (type $basefunc (sub (func (result i32))))
  (type $subfunc (sub $basefunc (func (result i32))))
  (func $sub (type $subfunc) i32.const 62)
  (table 1 funcref)
  (elem (i32.const 0) $sub)
  (func (export "subcall") (result i32 i32 i32)
    i32.const 0 call_indirect (type $basefunc)
    ref.func $sub call_ref $basefunc
    ref.func $sub ref.test (ref $basefunc))
  (func (export "handle") (result (ref $words))
    i32.const 42 i32.const 1 array.new $words)
  (func $churn (param $n i32) (local $live (ref $words))
    i32.const 87 i32.const 1 array.new $words local.set $live
    loop $again
      struct.new_default $box drop
      i32.const 6 array.new_default $words drop
      local.get $n i32.const 1 i32.sub local.tee $n br_if $again
    end
    local.get $live i32.const 0 array.get_u $words i32.const 87 i32.ne if unreachable end)
  (func (export "churn") (param i32) (result i32)
    i32.const 73 i32.const 2 array.new $words
    local.get 0 call $churn
    i32.const 1 array.get_u $words))
