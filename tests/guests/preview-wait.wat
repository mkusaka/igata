(component
  (import "wasi:io/poll@0.2.3" (instance $poll
    (export "pollable" (type $pollable (sub resource)))
    (type $items (list (borrow $pollable)))
    (type $indices (list u32))
    (export "poll" (func async (param "items" $items) (result $indices)))))
  (export "io" (instance $poll)))
