(component
  (import "calc" (func $a (param "value" u8) (result u32)))
  (import "api" (instance $api
    (export "later" (func async (param "key" string) (result string)))))
  (export "evaluate" (func $a))
  (export "service" (instance $api)))
