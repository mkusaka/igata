(component
 (import "external" (type $external (sub resource)))
 (core func $release (canon resource.drop $external))
 (core func $resolve (canon task.return))
 (core func $cancel (canon task.cancel))
 (core func $new (canon waitable-set.new))
 (core func $drop (canon waitable-set.drop))
 (core module $heap (memory (export "m") 1))
 (core instance $h (instantiate $heap))
 (alias core export $h "m" (core memory $m))
 (core func $poll (canon waitable-set.poll (memory $m)))
 (core instance $ops
  (export "release" (func $release)) (export "resolve" (func $resolve))
  (export "cancel" (func $cancel)) (export "new" (func $new))
  (export "poll" (func $poll)) (export "drop" (func $drop)))
 (core module $app
  (import "ops" "release" (func $release (param i32)))
  (import "ops" "resolve" (func $resolve))
  (import "ops" "cancel" (func $cancel))
  (import "ops" "new" (func $new (result i32)))
  (import "ops" "poll" (func $poll (param i32 i32)(result i32)))
  (import "ops" "drop" (func $drop (param i32)))
  (func (export "pending") (local i32)
    call $new local.tee 0 i32.const 0 call $poll if unreachable end
    local.get 0 call $drop
    call $cancel unreachable)
  (func (export "resolve") (param i32 i32)
    local.get 1 if local.get 0 call $release end
    call $resolve
    local.get 1 i32.eqz if local.get 0 call $release end)
  (func (export "cancel") (param i32 i32) (local i32)
    call $new local.tee 2 i32.const 0 call $poll i32.const 6 i32.ne if unreachable end
    local.get 2 call $drop
    local.get 1 if local.get 0 call $release end
    call $cancel
    local.get 1 i32.eqz if local.get 0 call $release end))
 (core instance $i (instantiate $app (with "ops" (instance $ops))))
 (func (export "pending") async (canon lift (core func $i "pending") async))
 (func (export "resolve") async (param "handle" (borrow $external)) (param "early" bool)
   (canon lift (core func $i "resolve") async))
 (func (export "cancel") async (param "handle" (borrow $external)) (param "early" bool)
   (canon lift (core func $i "cancel") async)))
