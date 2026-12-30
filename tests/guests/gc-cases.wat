(component
  (core module $m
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
  (core instance $i (instantiate $m))
  (type $kind (variant (case "empty") (case "number" u8) (case "inner" (option u32))))
  (export $public "choice" (type $kind))
  (func (export "maybe") (param "v" (option u32)) (result (option u32))
    (canon lift (core func $i "option") gc))
  (func (export "answer") (param "v" (result u64 (error string))) (result (result u64 (error string)))
    (canon lift (core func $i "answer") gc))
  (func (export "kind") (param "v" $public) (result $public)
    (canon lift (core func $i "kind") gc))
  (func (export "invalid") (result (option u32)) (canon lift (core func $i "invalid") gc)))
