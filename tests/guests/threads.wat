(module
  (import "wasi" "thread-spawn" (func $spawn (param i32) (result i32)))
  (import "env" "write" (func $write (param i32)))
  (memory $m (export "memory") 1 4 shared)
  (memory $extra i64 1 4 shared)
  (memory $private 1 3)
  (global $private_value (mut i32) (i32.const 42))
  (data (i32.const 8) "\ca\fe\00\00")
  (data $data "abcd")
  (func (export "seed") (result i32) i32.const 8 i32.atomic.load)
  (func (export "via_host") (param i32) local.get 0 call $write)
  (func (export "load") (param i32) (result i32) local.get 0 i32.atomic.load)
  (func (export "put") (param i32 i32) local.get 0 local.get 1 i32.atomic.store)
  (func (export "bump") (param i32) (result i32)
    (local i32)
    loop $next
      i32.const 0 i32.const 1 i32.atomic.rmw.add local.set 1
      local.get 0 i32.const 1 i32.sub local.tee 0 br_if $next
    end
    atomic.fence local.get 1)
  (func (export "cas8") (param i32 i32) (result i32)
      i32.const 0 local.get 0 local.get 1 i32.atomic.rmw8.cmpxchg_u offset=12)
  (func (export "sub16") (param i64) (result i64)
      i32.const 0 local.get 0 i64.atomic.rmw16.sub_u offset=12)
  (func (export "wait") (param i32 i32 i64) (result i32)
      local.get 0 local.get 1 local.get 2 memory.atomic.wait32)
  (func (export "wait64") (param i32 i64 i64) (result i32)
      local.get 0 local.get 1 local.get 2 memory.atomic.wait64)
  (func (export "wait_private") (result i32)
      i32.const 0 i32.const 0 i64.const 0 memory.atomic.wait32 $private)
  (func (export "notify") (param i32 i32) (result i32)
      local.get 0 local.get 1 memory.atomic.notify)
  (func (export "private_store") (param i32)
      local.get 0 global.set $private_value i32.const 0 local.get 0 i32.store $private)
  (func (export "private_read") (result i32 i32)
      global.get $private_value i32.const 0 i32.load $private)
  (func (export "vector") (param v128) i32.const 0 local.get 0 v128.store offset=32)
  (func (export "vector_read") (result v128) i32.const 32 v128.load)
  (func (export "grow") (param i32)(result i32) local.get 0 memory.grow)
  (func (export "grow_extra") (param i64)(result i64) local.get 0 memory.grow $extra)
  (func (export "grow_private") (param i32)(result i32) local.get 0 memory.grow $private)
  (func (export "exchange64") (param i64 i64) (result i64)
      local.get 0 local.get 1 i64.atomic.rmw.xchg $extra offset=8)
  (func (export "bulk")
      i32.const 0 i32.const 0 i32.const 4 memory.init $data
      i64.const 8 i32.const 0 i32.const 4 memory.copy $extra $m
      i32.const 4 i64.const 8 i32.const 4 memory.copy $m $extra
      i64.const 8 i32.const 1 i64.const 8 memory.fill $extra)
  (func (export "start") (param i32)(result i32) local.get 0 call $spawn)
  (func (export "wasi_thread_start") (param $tid i32) (param $ptr i32)
      local.get $ptr local.get $tid i32.atomic.store
      local.get $ptr i32.const 1 memory.atomic.notify drop
      local.get $ptr i32.const 128 i32.eq
      if i32.const 132 call $spawn drop end))
