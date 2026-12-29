(module
  (type $a freezable (struct (field (mut (ref null $a))) (field (mut i64))))
  (type $b (freeze $a) (struct (field (ref $b)) (field i64)))
  (global $alias (mut (ref null $a)) (ref.null $a))
  (func (export "cycle") (param i32) (result i64) (local $tmp (ref $a))
    struct.new_default $a local.tee $tmp global.set $alias
    local.get $tmp i64.const -1 struct.set $a 1
    local.get 0 if local.get $tmp local.get $tmp struct.set $a 0 end
    local.get $tmp ref.freeze $b $a struct.get $b 0 struct.get $b 1)
  (func (export "alias") (result i64) global.get $alias struct.get $a 1))
