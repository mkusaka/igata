(component
  (core type $entry (shared (func (param i32))))
  (core module $state
    (table (export "agents") shared 4 4 (ref null (shared func)))
    (memory (export "shared") 1 1 shared))
  (core instance $s (instantiate $state))
  (alias core export $s "agents" (core table $agents))
  (core func $spawn (canon thread.spawn-ref $entry))
  (core func $indirect (canon thread.spawn-indirect $entry $agents))
  (core func $count (canon thread.available_parallelism))
  (core instance $bindings (export "spawn" (func $spawn))
    (export "indirect" (func $indirect))
    (export "count" (func $count)))
  (core module $main
    (type $worker (shared (func (param i32))))
    (type $spawn (shared (func (param (ref null $worker) i32) (result i32))))
    (type $indirect (shared (func (param i32 i32) (result i32))))
    (type $count (shared (func (result i32))))
    (import "state" "agents" (table $agents shared 4 4 (ref null (shared func))))
    (import "state" "shared" (memory 1 1 shared))
    (import "threads" "spawn" (func $spawn (type $spawn)))
    (import "threads" "indirect" (func $indirect (type $indirect)))
    (import "threads" "count" (func $count (type $count)))
    (func $add (type $worker)
      i32.const 0 local.get 0 i32.atomic.rmw.add drop)
    (func $trap (type $worker) unreachable)
    (func $nested (type $worker)
      ref.func $add local.get 0 call $spawn drop)
    (func $wait (type $worker)
      i32.const 4 i32.const 0 i64.const -1 memory.atomic.wait32 drop)
    (elem declare func $add $trap $nested $wait)
    (func (export "blocked") (param i32)
      local.get 0 if
        ref.func $trap i32.const 0 call $spawn drop
        i32.const 0 call $wait
      else
        ref.func $wait i32.const 0 call $spawn drop
        unreachable
      end)
    (func (export "sum") (result i32)
      i32.const 0 i32.atomic.load)
    (func (export "count") (result i32) call $count)
    (func (export "direct") (param i32) (result i32)
      ref.func $add local.get 0 call $spawn)
    (func (export "nested") (param i32) (result i32)
      ref.func $nested local.get 0 call $spawn)
    (func (export "indirect") (param i32) (result i32)
      i32.const 0 ref.func $add table.set $agents
      i32.const 1 ref.func $trap table.set $agents
      local.get 0 i32.const 37 call $indirect))
  (core instance $i (instantiate $main (with "threads" (instance $bindings)) (with "state" (instance $s))))
  (func (export "blocked") (param "direction" u32) (canon lift (core func $i "blocked")))
  (func (export "direct") (param "n" u32) (result u32) (canon lift (core func $i "direct")))
  (func (export "indirect") (param "n" u32) (result u32) (canon lift (core func $i "indirect")))
  (func (export "nested") (param "n" u32) (result u32) (canon lift (core func $i "nested")))
  (func (export "count") (result u32) (canon lift (core func $i "count")))
  (func (export "sum") (result u32) (canon lift (core func $i "sum"))))
