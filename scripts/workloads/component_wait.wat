(component
  (core module $heap (memory (export "memory") 1))
  (core instance $h (instantiate $heap))
  (alias core export $h "memory" (core memory $memory))
  (type $s (stream u32))
  (core func $pair (canon stream.new $s))
  (core func $set (canon waitable-set.new))
  (core func $join (canon waitable.join))
  (core func $poll (canon waitable-set.poll (memory $memory)))
  (core instance $ops
    (export "pair" (func $pair)) (export "set" (func $set))
    (export "join" (func $join)) (export "poll" (func $poll)))
  (core module $guest
    (import "" "pair" (func $pair (result i64)))
    (import "" "set" (func $set (result i32)))
    (import "" "join" (func $join (param i32 i32)))
    (import "" "poll" (func $poll (param i32 i32) (result i32)))
    (global $target (mut i32) i32.const 0)
    (func (export "prepare") (param i32 i32)
      call $set global.set $target
      call $pair i32.wrap_i64 global.get $target call $join
      local.get 1 if (result i32) global.get $target else call $set end local.set 1
      block $done
        loop $next
          local.get 0 i32.eqz br_if $done
          call $pair i32.wrap_i64 local.get 1 call $join
          local.get 0 i32.const 1 i32.sub local.set 0
          br $next
        end
      end)
    (func (export "poll") (param i32)
      loop $next
        global.get $target i32.const 0 call $poll if unreachable end
        local.get 0 i32.const 1 i32.sub local.tee 0 br_if $next
      end))
  (core instance $i (instantiate $guest (with "" (instance $ops))))
  (func (export "prepare") (param "n" u32) (param "same" u32) (canon lift (core func $i "prepare")))
  (func (export "poll") (param "n" u32) (canon lift (core func $i "poll"))))
