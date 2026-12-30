(component
  (core func $set (canon waitable-set.new))
  (core func $poll (canon waitable-set.poll gc))
  (core func $close (canon waitable-set.drop))
  (core instance $ops
    (export "set" (func $set))
    (export "poll" (func $poll))
    (export "close" (func $close)))
  (core module $guest
    (import "" "set" (func $set (result i32)))
    (import "" "poll" (func $poll (param i32) (result i32 i32 i32)))
    (import "" "close" (func $close (param i32)))
    (func (export "run") (result i32) (local $id i32)
      call $set local.tee $id call $poll i32.or i32.or
      local.get $id call $close))
  (core instance $i (instantiate $guest (with "" (instance $ops))))
  (func (export "run") (result u32) (canon lift (core func $i "run"))))
