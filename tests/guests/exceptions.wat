(module
  (tag $problem (param i32))
  (tag $other)
  (func $raise (export "raise") (param i32)
    local.get 0 throw $problem)
  (func $bridge (param i32) local.get 0 call $raise)
  (func (export "catch") (param i32) (result i32)
    (block $ok (result i32)
      (try_table (catch $problem $ok)
        local.get 0 call $bridge)
      i32.const -1))
  (func (export "nested") (result i32)
    (block $ok (result i32)
      (try_table (catch $problem $ok)
        (block $inner
          (try_table (catch $other $inner)
            i32.const 71 throw $problem)))
      i32.const -1))
  (func (export "ref") (result i32)
    (block $ok (result i32)
      (try_table (catch $problem $ok)
        (block $ex (result exnref)
          (try_table (catch_all_ref $ex)
            i32.const 72 throw $problem)
          unreachable)
        throw_ref)
      i32.const -1))
  (func $noop nop)
  (func (export "legacy") (param i32) (result i32)
    try (result i32)
      local.get 0 if i32.const 91 call $bridge end i32.const 33
    catch $other i32.const -1
    catch $problem i32.const 1 i32.add
    catch_all i32.const -2
    end)
  (func (export "rethrow") (result i32)
    try (result i32)
      try (result i32)
        i32.const 44 throw $problem
      catch_all
        call $noop
        block rethrow 1 end unreachable
      end
    catch $problem
    end)
  (func (export "delegate") (result i32)
    try (result i32)
      try (result i32)
        try (result i32)
          i32.const 98 throw $problem
        delegate 1
      catch_all i32.const -1 end
    catch $problem end)
  (func (export "trapped")
    try unreachable catch_all nop end)
  (func (export "catchbody")
    try throw $other catch $other i32.const 11 throw $problem catch_all nop end))
