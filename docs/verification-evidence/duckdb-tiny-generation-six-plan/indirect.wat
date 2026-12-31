(module
  (type $ret_i32 (func (result i32)))
  (import "env" "__indirect_function_table" (table 1 2 funcref))
  (import "env" "__memory_base" (global i32))
  (func $slot_target (export "slot_target") (type $ret_i32)
    global.get 0)
  (func (export "slot_call") (result i32)
    i32.const 1 call_indirect (type $ret_i32)))
