(module
 (type $gen (func (result i32)))
 (type $reply (func (param i32) (result i32)))
 (type $k (cont $gen))
 (type $next (cont $reply))
 (tag $yield (param i32) (result i32))
 (func $inner (result i32) i32.const 7 suspend $yield)
 (func $f (type $gen) call $inner i32.const 2 i32.mul)
 (func $id (type $reply) local.get 0)
 (elem declare func $f $id)
 (func (export "run") (result i32) (local $c (ref null $next))
   block $got (result i32 (ref $next))
     ref.func $f cont.new $k resume $k (on $yield $got)
     return
   end
   local.set $c i32.const 3 i32.add local.get $c resume $next)
 (func (export "bound") (result i32)
   i32.const -12 ref.func $id cont.new $next cont.bind $next $k resume $k)
 (func (export "reuse") (result i32) (local $c (ref null $next))
   i32.const 1 ref.func $id cont.new $next local.tee $c resume $next
   local.get $c resume $next)
 (func (export "empty") (result i32) ref.null $k resume $k)
 (func (export "unhandled") (result i32) ref.func $f cont.new $k resume $k)
 (tag $fail (param i32))
 (func $catch (type $gen)
   block $bad (result i32)
     try_table (result i32) (catch $fail $bad)
       i32.const 2 suspend $yield
     end
     return
   end
   i32.const 1 i32.add)
 (elem declare func $catch)
 (func (export "raise") (result i32)
   block $got (result i32 (ref $next))
     ref.func $catch cont.new $k resume $k (on $yield $got)
     return
   end
   resume_throw $next $fail)
 (tag $swap (result i32))
 (type $receiver (func (param i32 (ref $next)) (result i32)))
 (type $rc (cont $receiver))
 (func $recv (type $receiver)
    local.get 0 local.get 1 resume $next)
 (func $send (type $gen)
    i32.const 13 ref.func $recv cont.new $rc switch $rc $swap i32.const 4 i32.add)
 (elem declare func $send $recv)
 (func (export "exchange") (result i32)
   ref.func $send cont.new $k resume $k (on $swap switch))
 (func (export "byref") (result i32) (local $c (ref null $next))
   block $got (result i32 (ref $next))
     ref.func $catch cont.new $k resume $k (on $yield $got)
     return
   end
   local.set $c drop
   block $ex (result exnref)
     try_table (catch_all_ref $ex)
       i32.const 40 throw $fail
     end
     unreachable
   end
   local.get $c resume_throw_ref $next)
 (type $vector (func (param v128) (result i32)))
 (type $vk (cont $vector))
 (func $upper (type $vector) local.get 0 i32x4.extract_lane 3)
 (elem declare func $upper)
 (func (export "wide") (result i32)
   v128.const i32x4 1 2 3 42 ref.func $upper cont.new $vk cont.bind $vk $k resume $k)
 (func (export "fresh") (result i32)
   block $caught (result i32)
     try_table (result i32) (catch $fail $caught)
       i32.const 37 ref.func $catch cont.new $k resume_throw $k $fail
     end
     unreachable
   end)
)
