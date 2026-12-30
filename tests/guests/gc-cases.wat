(component
  (core rec
      (type $tagged (sub (struct (field i8))))
      (type $absent (sub final $tagged (struct (field i8))))
      (type $present (sub final $tagged (struct (field i8 i32)))))
  (core type $finish (func (param (ref $tagged))))
  (core func $finish (canon task.return (result (option u32)) gc (core-type $finish)))
  (core instance $env (export "finish" (func $finish)))
  (core module $m
    (rec
      (type $tagged (sub (struct (field i8))))
      (type $absent (sub final $tagged (struct (field i8))))
      (type $present (sub final $tagged (struct (field i8 i32)))))
    (import "" "finish" (func $finish (param (ref $tagged))))
    (func (export "tagged") (param (ref $tagged)) local.get 0 call $finish)
    (func (export "bad-tag") i32.const 1 struct.new $absent call $finish)
    (func (export "out-of-range") i32.const 255 i32.const 42 struct.new $present call $finish)
    (type $bytes (array i8))
    (rec
      (type $option (sub (struct)))
      (type $none (sub final $option (struct)))
      (type $some (sub final $option (struct (field i32)))))
    (rec
      (type $answer (sub (struct)))
      (type $ok (sub final $answer (struct (field i64))))
      (type $err (sub final $answer (struct (field (ref null $bytes))))))
    (rec
      (type $kind (sub (struct)))
      (type $empty (sub final $kind (struct)))
      (type $number (sub final $kind (struct (field i8))))
      (type $inner (sub final $kind (struct (field (ref null $option))))))
    (func (export "option") (param (ref null $option)) (result (ref null $option))
      local.get 0 ref.test (ref $some) if
        local.get 0 ref.cast (ref $some) struct.get $some 0 i32.const 1 i32.add
        struct.new $some return
      end struct.new $none)
    (func (export "answer") (param (ref null $answer)) (result (ref null $answer)) local.get 0)
    (func (export "kind") (param (ref null $kind)) (result (ref null $kind)) local.get 0)
    (func (export "invalid") (result (ref null $option)) struct.new $option))
  (core instance $i (instantiate $m (with "" (instance $env))))
  (type $kind (variant (case "empty") (case "number" u8) (case "inner" (option u32))))
  (export $public "choice" (type $kind))
  (func (export "tagged") async (param "v" (option u32)) (result (option u32))
    (canon lift (core func $i "tagged") async gc))
  (func (export "bad-tag") async (result (option u32)) (canon lift (core func $i "bad-tag") async gc))
  (func (export "out-of-range") async (result (option u32)) (canon lift (core func $i "out-of-range") async gc))
  (func (export "maybe") (param "v" (option u32)) (result (option u32))
    (canon lift (core func $i "option") gc))
  (func (export "answer") (param "v" (result u64 (error string))) (result (result u64 (error string)))
    (canon lift (core func $i "answer") gc))
  (func (export "kind") (param "v" $public) (result $public)
    (canon lift (core func $i "kind") gc))
  (func (export "invalid") (result (option u32)) (canon lift (core func $i "invalid") gc)))
