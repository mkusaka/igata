(module
  (type $gen (func (result i32)))
  (type $reply (func (param i32) (result i32)))
  (type $k (cont $gen))
  (type $next (cont $reply))
  (tag $pause (param i32) (result i32))
  (func $producer (type $gen)
    ;; The resume destination is slot zero but the whole function needs eight.
    i32.const 7 suspend $pause
    i32.const 1 i32.const 1 i32.const 1 i32.const 1
    i32.const 1 i32.const 1 i32.const 1
    i32.add i32.add i32.add i32.add i32.add i32.add i32.add)
  (func $identity (type $reply) local.get 0)
  (elem declare func $producer $identity)
  (func (export "create") (local i32 i32 i32)
    ref.func $producer cont.new $k drop)
  (func (export "bind") (result i32)
    i32.const 19 ref.func $identity cont.new $next cont.bind $next $k drop
    i32.const 19)
  (func (export "park") (result (ref $next))
    block $got (result i32 (ref $next))
      ref.func $producer cont.new $k resume $k (on $pause $got)
      unreachable
    end
    return)
  (func $resume (export "resume") (param (ref $next)) (result i32) (local i32 i32)
    i32.const 35 local.get 0 resume $next)
  (func (export "nested") (param (ref $next)) (result i32) local.get 0 call $resume)
  (func $large (local i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32 i32))
  (func (export "small") (result i32)
    ;; Retired callee slots must not become part of the suspended parent.
    call $large
    i32.const 11 ref.func $identity cont.new $next resume $next)
  (func $reserve
    call $large
    ref.func $producer cont.new $k drop)
  (func (export "regrow")
    ;; The intervening large call leaves private scratch capacity behind.
    ;; A new saved handle now consumes one slot when the caller resumes.
    call $reserve
    i32.const 1 i32.const 2 i32.const 3 i32.const 4
    i32.const 5 i32.const 6 i32.const 7 i32.const 8
    i32.const 9 i32.const 10 i32.const 11 i32.const 12
    i32.const 13 i32.const 14 i32.const 15 i32.const 16
    drop drop drop drop drop drop drop drop
    drop drop drop drop drop drop drop drop)
  (func (export "ok") (result i32) i32.const 42))
