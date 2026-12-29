(module
 (memory 1)
 (func (export "lanes") (result i32 i32 i32 i32)
    vec.i8.length vec.i16.length vec.f32.length vec.i64.length)
 (func (export "mul") (param i32) (result i32)
    i32.const 5 vec.i8.splat i32.const 52 vec.i8.splat vec.i8.mul local.get 0 vec.i8.extract_lane_u)
 (func (export "load") (result i32)
    i32.const 0 i32.const 18 vec.i32.splat vec.i32.store
    i32.const 0 vec.i32.load i32.const 2 i32.const 13 vec.i32.replace_lane
    vec.i32.reverse vec.i32.extract_lane_imm 1)
 (func (export "sat") (result i64)
    i64.const 27 vec.i64.splat i64.const -5 vec.i64.splat vec.i64.add_sat_u vec.i64.extract_lane_imm 1)
 (func (export "combine") (result i32)
    i32.const 3 vec.i16.splat i32.const 8 vec.i16.splat vec.i16.concat_odd
    i32.const 3 vec.i16.lshl i32.const 15 vec.i16.extract_lane_mod_u)
 (func (export "narrow") (result i32)
    i64.const -3 vec.i64.splat i64.const 4294967296 vec.i64.splat vec.i64.narrow_u
    vec.i32.extract_lane_imm 3))
