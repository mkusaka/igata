(component
  (import "offset" (value $offset u32))
  (import "labels" (value $labels (list string)))
  (import "transform" (func $transform (param "n" u32) (result u8)))
  (start $transform (value $offset) (result (value $out)))
  (export "out" (value $out))
  (export "names" (value $labels)))
