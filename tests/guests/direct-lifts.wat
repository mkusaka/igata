(component
  (import "echo" (func $echo (param "values" (list string)) (result (list string))))
  (core func $pass (canon lower (func $echo) gc))
  (core func $new (canon waitable-set.new))
  (core func $drop (canon waitable-set.drop))
  (func (export "roundtrip") (param "values" (list string)) (result (list string))
    (canon lift (core func $pass) gc))
  (func (export "new-set") (result u32) (canon lift (core func $new)))
  (func (export "drop-set") (param "handle" u32) (canon lift (core func $drop))))
