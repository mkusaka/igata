(component
  (import "first" (value $first u16))
  (import "second" (value $second u16))
  (import "initialize" (func $initialize async (result u16)))
  (import "after" (func $after (param "value" u16) (result u16)))
  (start $initialize (result (value $initial)))
  (component $worker
    (import "initial" (value $initial u16))
    (import "after" (func $after (param "value" u16) (result u16)))
    (start $after (value $initial) (result (value $result)))
    (export "ready" (value $result)))
  (instance $worker (instantiate $worker
    (with "initial" (value $initial))
    (with "after" (func $after))))
  (export "first-value" (value $first))
  (export "second-value" (value $second))
  (export "worker" (instance $worker)))
