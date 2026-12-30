(module
  (import "env" "same" (tag $left))
  (import "env" "raise" (func $raise))
  (import "env" "same" (tag $right))
  (import "env" "same" (tag $payload (param i32)))
  (tag $internal (param i64 v128 externref))
  (export "left" (tag $left))
  (export "right" (tag $right))
  (export "payload" (tag $payload))
  (func (export "guest") (result i32)
    block $hit
      block $miss
        try_table (catch $right $hit) (catch_all $miss)
          throw $left
        end
      end
      i32.const 0 return
    end
    i32.const 1)
  (func (export "host") (result i32)
    block $hit
      block $miss
        try_table (catch $right $hit) (catch_all $miss)
          call $raise
        end
      end
      i32.const 0 return
    end
    i32.const 1)
  (func (export "value") (result i32)
    block $hit (result i32)
      try_table (catch $payload $hit)
        i32.const 42 throw $payload
      end
      unreachable
    end)
  (export "detail" (tag $internal))
  (func (export "forward") (result i32)
    block $hit (result i32)
      try_table (catch $payload $hit)
        call $raise
      end
      unreachable
    end)
  (func (export "escape") call $raise)
  (func (export "detail-throw") (param externref)
    i64.const -1 v128.const i64x2 7 11 local.get 0 throw $internal)
  (func (export "fresh")
    block $hit
      try_table (catch_all $hit)
        call $raise
      end
    end
    i32.const 91 throw $payload)
  (func (export "after")
    block $hit
      try_table (catch_all $hit)
        call $raise
      end
    end
    unreachable)
  (tag $provided (param i32))
  (export "provided" (tag $provided))
  (export "provided-alias" (tag $provided))
  (func (export "provide") i32.const 61 throw $provided)
  (func (export "own") (result i32)
    block $hit (result i32)
      try_table (catch $provided $hit)
        call $raise
      end
      unreachable
    end))
