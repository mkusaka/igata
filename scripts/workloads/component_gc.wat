(component
  (core module $m
    (type $octets (array i8))
    (type $units (array i16))
    (func (export "octets") (param (ref $octets)) (result (ref $octets)) local.get 0)
    (func (export "units") (param (ref $units)) (result (ref $units)) local.get 0))
  (core instance $m (instantiate $m))
  (func (export "numbers") (param "xs" (list s16)) (result (list s16))
    (canon lift (core func $m "units") gc))
  (func (export "bytes") (param "xs" (list u8)) (result (list u8))
    (canon lift (core func $m "octets") gc))
  (func (export "text") (param "s" string) (result string)
    (canon lift (core func $m "octets") gc))
  (func (export "wide") (param "s" string) (result string)
    (canon lift (core func $m "units") gc string-encoding=utf16))
  ;; One allocation per call. Returning a fixed, aligned region keeps the
  ;; linear measurement independent of allocator growth and fragmentation.
  (core module $linear
    (memory (export "bytes") 4)
    (func (export "allocate") (param i32 i32 i32 i32) (result i32)
      local.get 3 i32.const 262080 i32.gt_u if unreachable end i32.const 64)
    (func (export "identity") (param i32 i32) (result i32)
      i32.const 0 local.get 0 i32.store
      i32.const 4 local.get 1 i32.store
      i32.const 0))
  (core instance $linear (instantiate $linear))
  (alias core export $linear "bytes" (core memory $memory))
  (alias core export $linear "allocate" (core func $allocate))
  (alias core export $linear "identity" (core func $identity))
  (func (export "linear-numbers") (param "xs" (list s16)) (result (list s16))
    (canon lift (core func $identity) (memory $memory) (realloc $allocate)))
  (func (export "linear-bytes") (param "xs" (list u8)) (result (list u8))
    (canon lift (core func $identity) (memory $memory) (realloc $allocate)))
  (func (export "linear-text") (param "s" string) (result string)
    (canon lift (core func $identity) (memory $memory) (realloc $allocate)))
  (func (export "linear-wide") (param "s" string) (result string)
    (canon lift (core func $identity) (memory $memory) (realloc $allocate) string-encoding=utf16)))
