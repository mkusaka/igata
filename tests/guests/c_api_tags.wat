(module
  (import "env" "same" (tag $left))
  (import "env" "raise" (func $raise))
  (import "env" "same" (tag $right))
  (import "env" "same" (tag $payload (param i32)))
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
    end))
