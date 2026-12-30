(module
  (tag $recover (param i32))
  (tag $failed (param i64))
  (global $runs (mut i32) i32.const 0)
  (func $cleanup (param i32)
    global.get $runs i32.const 1 i32.add global.set $runs
    local.get 0 if i64.const 263 throw $failed end)
  (func (export "runs") (result i32) global.get $runs)
  ;; The protected body cannot raise. The handler still contains another
  ;; protected region and a rethrow target.
  (func (export "dead") (result i32)
    try (result i32)
      i32.const 37
    catch $recover
      drop
      try
        i32.const 1 call $cleanup
      catch_all
        rethrow 0
      end
      i32.const -1
    end)
  ;; Rethrow the *outer* i32 exception across a new i64 exception.
  (func (export "outer") (param i32) (result i32) (local i32)
    try (result i32)
      try (result i32)
        i32.const 41 throw $recover
      catch $recover
        local.set 1
        try
          local.get 0 call $cleanup
        catch_all
          rethrow 1
        end
        local.get 1 i32.const 1 i32.add
      end
    catch $recover
      i32.const 2 i32.add
    end)
  ;; Rethrow the *inner* exception through a typed handler.
  (func (export "inner") (result i64)
    try (result i64)
      try (result i64)
        i32.const 11 throw $recover
      catch $recover
        drop
        try
          i32.const 1 call $cleanup
        catch_all
          rethrow 0
        end
        i64.const -1
      end
    catch $failed
      i64.const 7 i64.add
    end)
  (func (export "skip") (result i32)
    try (result i32)
      try (result i32)
        try (result i32)
          i32.const 9 throw $recover
        delegate 1
      catch $recover
        drop i32.const -1
      end
    catch $recover
      i32.const 13 i32.add
    end))
