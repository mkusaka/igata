(component
  (core module $data
    (memory (export "mem") 1)
    (data (i32.const 0) "abc\ff"))
  (core instance $d (instantiate $data))
  (alias core export $d "mem" (core memory $mem))
  (core func $new (canon error-context.new (memory $mem)))
  (func (export "message") (param "start" u32) (param "size" u32) (result error-context)
    (canon lift (core func $new))))
