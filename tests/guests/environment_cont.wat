(module
  (type $gen (func (result i32)))
  (type $reply (func (param i32) (result i32)))
  (type $k (cont $gen))
  (type $next (cont $reply))
  (type $yielded (func (result i32 (ref $next))))
  (type $receiver (func (param i32 (ref $next)) (result i32)))
  (type $rc (cont $receiver))
  (tag $yield (param i32) (result i32))
  (tag $fail (param i32))
  (tag $swap (result i32))
  (memory 1)
  (func $genfn (type $gen)
    block $bad (result i32)
      try_table (result i32) (catch $fail $bad)
        i32.const 7 suspend $yield i32.const 2 i32.mul
      end
      return
    end
    i32.const 1 i32.add)
  (func $id (type $reply) local.get 0)
  (func $recv (type $receiver)
    local.get 0 local.get 1 resume $next)
  (global $target (mut (ref null $gen)) (ref.null $gen))
  (env $e (global $target) (type $k $next $yielded $rc) (func $genfn $id $recv) (tag $yield $fail $swap))
  (func (export "install") (param i32)
    i32.const 0 local.get 0 func.new 0 $gen $e global.set $target)
  (func (export "run") (param i32) (result i32)
    i32.const 0 local.get 0 func.new 0 $gen $e call_ref $gen)
  (func (export "launch") (param i32) (result i32) (local $c (ref null $next))
    block $got (result i32 (ref $next))
      i32.const 0 local.get 0 func.new 0 $gen $e cont.new $k
      resume $k (on $yield $got) (on $swap switch)
      return
    end
    local.set $c i32.const 3 i32.add local.get $c resume $next)
)
