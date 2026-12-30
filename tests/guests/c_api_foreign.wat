(module
  (import "env" "seed" (global $seed externref))
  (import "env" "echo" (func $echo (param externref) (result externref)))
  (import "env" "table" (table $table 1 2 externref))
  (global $saved (export "saved") (mut externref) (ref.null extern))
  (func $init
    global.get $seed call $echo global.set $saved
    i32.const 0 global.get $saved table.set $table)
  (start $init)
  (func (export "run") (param externref) (result externref)
    local.get 0 call $echo global.set $saved
    i32.const 0 table.get $table)
  (func (export "convert") (param externref) (result externref)
    local.get 0 any.convert_extern extern.convert_any))
