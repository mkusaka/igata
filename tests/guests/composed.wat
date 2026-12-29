(module
  (type $ty (func (param i32) (result i32)))
  (type $a freezable (struct (field (mut i32))))
  (type $b (freeze $a) (struct (field i32)))
  (type $bytes (array i8))
  (memory $m 1)
  (func $double (type $ty) local.get 0 i32.const 2 i32.mul)
  (env $e (func $double))
  (data $code_call (i32.const 8) "\00\20\00\10\00\0b")
  (global $g stringref (string.const "🦀"))
  (func (export "mixed") (result i32 i32 i32 i32 i32 i32 i32)
    i32.const 19 i32.const 8 i32.const 6 func.new $m $ty $e call_ref $ty
    i32.const 17 struct.new $a ref.freeze $b $a struct.get $b 0
    i32.const 7 vec.i8.splat i32.const 4 vec.i8.extract_lane_u
    global.get $g string.measure_wtf16
    i32.const 8 i32.const 6 array.new_memory $bytes $m i32.const 1 array.get_u $bytes
    f32.const 2 f32.sqrt_ceil i32.reinterpret_f32
    f32.const 3 f16x8.splat f16x8.extract_lane 3 i32.trunc_f32_s))
