(module
 (type $cell (shared (struct (field (mut i64)))))
 (type $vec (shared (array (mut i32))))
 (global $total (shared mut i32) (i32.const 0))
 (global $private (mut i32) (i32.const 0))
 (global $s (shared (ref $cell)) i64.const 1 struct.new $cell)
 (global $a (shared (ref $vec)) i32.const 3 array.new_default $vec)
 (table $refs shared 1 2 (ref null (shared eq)))
 (func (export "increment") (param $n i32)
   loop $again
    i32.const 1 global.atomic.rmw.add seqcst $total drop
    global.get $s i64.const 2 struct.atomic.rmw.add seqcst $cell 0 drop
    global.get $a i32.const 1 i32.const 3 array.atomic.rmw.add seqcst $vec drop
    global.get $private i32.const 1 i32.add global.set $private
    local.get $n i32.const 1 i32.sub local.tee $n br_if $again
   end)
 (func (export "count") (result i32 i64 i32 i32)
    global.atomic.get seqcst $total
    global.get $s struct.get $cell 0
    global.get $a i32.const 1 array.get $vec
    global.get $private)
 (func (export "replace") (result i32)
    i32.const 0 global.get $s table.atomic.set seqcst $refs
    i32.const 0 global.get $s global.get $a table.atomic.rmw.cmpxchg seqcst $refs
    global.get $s ref.eq)
 (func (export "check") (result i32)
    i32.const 0 table.get $refs global.get $a ref.eq)
 (func (export "bad")
    global.get $a i32.const 3 array.atomic.get seqcst $vec drop))
