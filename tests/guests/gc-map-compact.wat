(component
 (type $dict (map string string))
 (component $c
   (alias outer 1 $dict (type $d))
   (core module $app
     (rec (type $k (array i32)) (type $s (array i16)))
     (type $row (struct (field arrayref arrayref)))
     (type $rows (array (ref null $row)))
     (func (export "id") (param (ref null $rows)) (result (ref null $rows)) local.get 0))
   (core instance $app (instantiate $app))
   (func (export "id") (param "x" $d) (result $d) (canon lift (core func $app "id") gc string-encoding=latin1+utf16)))
 (instance $c (instantiate $c))
 (alias export $c "id" (func $id))
 (export "id" (func $id)))
