(module
  (global $count (mut i64) (i64.const 0))
  (func (export "count") (param i64) (result i64)
    global.get $count local.get 0 i64.add global.set $count global.get $count)
  (func (export "spin") (loop $l br $l)))
