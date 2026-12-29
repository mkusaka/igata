(module
  (global $g stringref (string.const "A🦀"))
  (global $h stringref (global.get $g))
  (func (export "present") (result i32) global.get $h ref.is_null i32.eqz))
