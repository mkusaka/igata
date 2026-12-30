(component
  (import "calc" (func $a (param "value" u8) (result u32)))
  (import "api" (instance $api
    (export "later" (func async (param "key" string) (result string)))))
  (import "versioned-api" (instance $versioned
    (export "example:registry/store/reader@1" (version-suffix ".2.3")
      (instance (export "probe" (func (result u32)))))))
  (alias export $versioned "example:registry/store/reader@1" (instance $probe))
  (export "versioned-reader" (instance $probe))
  (export "evaluate" (func $a))
  (export "service" (instance $api))
  (export "example:registry/store/reader@1" (version-suffix ".2.3") (instance $api))
  (instance $bundle
    (export "example:registry/store/reader@1" (version-suffix ".2.3") (instance $api)))
  (alias export $bundle "example:registry/store/reader@1" (instance $reader))
  (export "catalog" (instance $bundle))
  (export "reader" (instance $reader)))
