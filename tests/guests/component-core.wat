(component
  (core module $provider
    (memory 1)
    (func (export "first") (result i32) i32.const 17)
    (func (export "second") (result i32) i32.const 25))
  (core instance $p (instantiate $provider))
  (core module $a
    (import "numbers" (item "first") (item "second") (func (result i32)))
    (type $bytes (array (mut i8)))
    (rec (type $s (descriptor $meta) (struct (field i32)))
         (type $meta (describes $s) (struct (field i32))))
    (memory $buf 8 16 (pagesize 1))
    (memory $shared 1 1 shared)
    (tag $e (param i32))
    (func (export "check") (result i32) (local $a (ref $bytes))
      i32.const 8 array.new_default $bytes local.set $a
      local.get $a i32.const 0 call 0 i32.store (type $bytes) offset=1
      i32.const 0 local.get $a i32.const 1 i32.load (type $bytes) i32.atomic.store $shared acqrel
      i32.const 0 i32.const 8 memory.discard $buf
      i64.const -1 i64.const 0 i64.const 1 i64.const 0 i64.add128
      i64.const 1 i64.ne if unreachable end drop
      try (result i32)
        i32.const 0 i32.atomic.load $shared acqrel throw $e
      catch $e
        call 1 struct.new $meta struct.new_desc $s
        ref.get_desc $s struct.get $meta 0
        i32.const 0 i32.atomic.load $shared acqrel i32.add
      end))
  (core instance $i (instantiate $a (with "numbers" (instance $p))))
  (func (export "check") (result u32) (canon lift (core func $i "check"))))
