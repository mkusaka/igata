(component
  (import "offset" (value $offset u32))
  (import "labels" (value $labels (list string)))
  (import "transform" (func $transform (param "n" u32) (result u8)))
  (import "settings" (instance $settings
    (export "count" (value u32))
    (export "group" (instance
      (export "inner" (value string))
      (export "keep" (func (result u32)))
      (export "extra" (func (result u32)))))))
  (component $project
    (import "group" (instance $input
      (export "inner" (value string))
      (export "keep" (func (result u32)))))
    (export "part" (instance $input)))
  (alias export $settings "count" (value $count))
  (alias export $settings "group" (instance $g))
  (instance $projected (instantiate $project (with "group" (instance $g))))
  (alias export $projected "part" (instance $part))
  (instance $wrapper (export "part" (instance $part)))
  (export "config" (instance $wrapper))
  (export "count" (value $count))
  (start $transform (value $offset) (result (value $out)))
  (export "out" (value $out))
  (export "names" (value $labels)))
