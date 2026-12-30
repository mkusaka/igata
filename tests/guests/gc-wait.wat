(component
  (import "later" (func $later async (result u32)))
  (core type $cell (struct (field (mut i32))))
  (core type $sig (func (param (ref null $cell)) (result i32)))
  (core func $later (canon lower (func $later) async gc (core-type $sig)))
  (core func $new (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $wait (canon waitable-set.wait (; no memory ;) gc))
  (core func $poll (canon waitable-set.poll gc))
  (core func $drop (canon waitable-set.drop))
  (core func $finish (canon subtask.drop))
  (core instance $env
    (export "later" (func $later)) (export "new" (func $new)) (export "drop" (func $drop))
    (export "join" (func $join)) (export "wait" (func $wait)) (export "poll" (func $poll))
    (export "finish" (func $finish)))
  (core module $app
    (type $cell (struct (field (mut i32))))
    (import "" "later" (func $later (param (ref null $cell)) (result i32)))
    (import "" "new" (func $new (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "drop" (func $drop (param i32)))
    (import "" "wait" (func $wait (param i32) (result i32 i32 i32)))
    (import "" "poll" (func $poll (param i32) (result i32 i32 i32)))
    (import "" "finish" (func $finish (param i32)))
    (func (export "batch") (param $n i32) (result i32)
      (local $set i32) (local $id i32) (local $first i32) (local $last i32) (local $i i32)
      call $new local.set $set
      loop $launch
        struct.new_default $cell call $later i32.const 4 i32.shr_u local.set $id
        local.get $i i32.eqz if local.get $id local.set $first end
        local.get $id local.get $set call $join
        local.get $i i32.const 1 i32.add local.tee $i local.get $n i32.lt_u br_if $launch
      end
      local.get $set call $poll i32.or i32.or if unreachable end
      loop $collect
        local.get $set call $wait
        i32.const 2 i32.ne if unreachable end
        local.set $id
        i32.const 1 i32.ne if unreachable end
        ;; The first task needs an extra poll. Deliver it after wrapping.
        local.get $i i32.const 1 i32.eq
        if
          local.get $id local.get $first i32.ne if unreachable end
        else
          local.get $id local.get $last i32.le_u if unreachable end
        end
        local.get $id local.tee $last call $finish
        local.get $i i32.const 1 i32.sub local.tee $i br_if $collect
      end
      local.get $set call $drop local.get $n)
    (func (export "go") (result i32) (local $cell (ref null $cell)) (local $set i32) (local $id i32)
      struct.new_default $cell local.tee $cell call $later i32.const 4 i32.shr_u local.tee $id
      call $new local.tee $set call $join
      local.get $set call $poll i32.or i32.or if unreachable end
      local.get $set call $wait
      i32.const 2 i32.ne if unreachable end
      local.get $id i32.ne if unreachable end
      i32.const 1 i32.ne if unreachable end
      local.get $id call $finish local.get $set call $drop
      local.get $cell struct.get $cell 0))
  (core instance $i (instantiate $app (with "" (instance $env))))
  (func (export "batch") (param "n" u32) (result u32) (canon lift (core func $i "batch")))
  (func (export "go") (result u32) (canon lift (core func $i "go"))))
