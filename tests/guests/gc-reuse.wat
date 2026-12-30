(component
  (component $child
    (core type $bytes (array i8))
    (core type $ret (func (param (ref null $bytes))))
    (core func $ret (canon task.return (result (list u8)) gc (core-type $ret)))
    (core instance $env (export "ret" (func $ret)))
    (core module $lib
      (rec
        (type $tagged (sub (struct (field i8))))
        (type $absent (sub final $tagged (struct (field i8))))
        (type $present (sub final $tagged (struct (field i8 i32)))))
      (type $words (array i32))
      (type $options (array (ref $tagged)))
      (type $bytes (array i8))
      (type $parcel (struct (field (ref $bytes) i32)))
      (type $parcels (array (ref $parcel)))
      (type $mut (array (mut i8)))
      (type $pair (struct (field (ref null $bytes) i32)))
      (import "" "ret" (func $ret (param (ref null $bytes))))
      (func (export "pass") (param (ref $parcels)) (result (ref $parcels)) local.get 0)
      (func (export "words") (param (ref $words)) (result (ref $words)) local.get 0)
      (func (export "options") (param (ref $options)) (result (ref $options)) local.get 0)
      (func (export "option") (param (ref $tagged)) (result (ref $tagged)) local.get 0)
      (func (export "complete") (param (ref null $bytes)) local.get 0 call $ret)
      (func (export "id") (param (ref null $bytes)) (result (ref null $bytes)) local.get 0)
      (func (export "changed") (param (ref null $mut)) (result (ref null $mut))
        local.get 0 i32.const 0 i32.const 55 array.set $mut local.get 0)
      (func (export "pair") (param (ref null $pair)) (result (ref null $pair)) local.get 0))
    (core instance $lib (instantiate $lib (with "" (instance $env))))
    (type $items (list (tuple (list u8) (stream u8))))
    (func (export "pass") (param "items" $items) (result $items)
      (canon lift (core func $lib "pass") gc))
    (func (export "words") (param "v" (list u32)) (result (list u32))
      (canon lift (core func $lib "words") gc))
    (func (export "options") (param "v" (list (option u32))) (result (list (option u32)))
      (canon lift (core func $lib "options") gc))
    (func (export "option") (param "v" (option u32)) (result (option u32))
      (canon lift (core func $lib "option") gc))
    (func (export "complete") async (param "v" (list u8)) (result (list u8))
      (canon lift (core func $lib "complete") async gc))
    (func (export "id") (param "v" (list u8)) (result (list u8)) (canon lift (core func $lib "id") gc))
    (func (export "text") (param "v" string) (result string) (canon lift (core func $lib "id") gc))
    (func (export "changed") (param "v" (list u8)) (result (list u8)) (canon lift (core func $lib "changed") gc))
    (func (export "pair") (param "v" (tuple (list u8) u32)) (result (tuple (list u8) u32))
      (canon lift (core func $lib "pair") gc)))
  (instance $c (instantiate $child))
  (core type $bytes (array i8))
  (core type $mut (array (mut i8)))
  (core rec
      (type $tagged (sub (struct (field i8))))
      (type $absent (sub final $tagged (struct (field i8))))
      (type $present (sub final $tagged (struct (field i8 i32)))))
  (core type $o (func (param (ref $tagged)) (result (ref $tagged))))
  (core type $pair (struct (field (ref null $bytes) i32)))
  (core type $a (func (param (ref null $bytes)) (result (ref null $bytes))))
  (core type $b (func (param (ref null $mut)) (result (ref null $mut))))
  (core type $p (func (param (ref null $pair)) (result (ref null $pair))))
  (core type $cell (struct (field (mut (ref null $bytes)))))
  (core type $async (func (param (ref null $bytes) (ref $cell)) (result i32)))
  (type $stream (stream u8))
  (core func $new (canon stream.new $stream))
  (core func $drop-r (canon stream.drop-readable $stream))
  (core func $drop-w (canon stream.drop-writable $stream))
  (core func $pass (canon lower (func $c "pass") gc))
  (core func $words (canon lower (func $c "words") gc))
  (core func $options (canon lower (func $c "options") gc))
  (core func $option (canon lower (func $c "option") gc (core-type $o)))
  (core func $complete (canon lower (func $c "complete") async gc (core-type $async)))
  (core func $id (canon lower (func $c "id") gc (core-type $a)))
  (core func $text (canon lower (func $c "text") gc (core-type $a)))
  (core func $changed (canon lower (func $c "changed") gc (core-type $b)))
  (core func $pair (canon lower (func $c "pair") gc (core-type $p)))
  (core instance $api
    (export "new" (func $new))
    (export "drop-r" (func $drop-r)) (export "drop-w" (func $drop-w))
    (export "pass" (func $pass))
    (export "words" (func $words))
    (export "options" (func $options))
    (export "option" (func $option))
    (export "complete" (func $complete))
    (export "id" (func $id)) (export "text" (func $text))
    (export "changed" (func $changed)) (export "pair" (func $pair)))
  (core module $m
    (type $bytes (array i8))
    (type $mut (array (mut i8)))
    (type $pair (struct (field (ref null $bytes) i32)))
    (rec
      (type $tagged (sub (struct (field i8))))
      (type $absent (sub final $tagged (struct (field i8))))
      (type $present (sub final $tagged (struct (field i8 i32)))))
    (type $options (array (ref $tagged)))
    (type $words (array i32))
    (type $cell (struct (field (mut (ref null $bytes)))))
    (type $parcel (struct (field (ref $bytes) i32)))
    (type $parcels (array (ref $parcel)))
    (import "" "new" (func $new (result i64)))
    (import "" "drop-r" (func $drop-r (param i32)))
    (import "" "drop-w" (func $drop-w (param i32)))
    (import "" "pass" (func $pass (param (ref $parcels)) (result (ref $parcels))))
    (import "" "words" (func $words (param (ref $words)) (result (ref $words))))
    (import "" "options" (func $options (param (ref $options)) (result (ref $options))))
    (import "" "option" (func $option (param (ref $tagged)) (result (ref $tagged))))
    (import "" "complete" (func $complete (param (ref null $bytes) (ref $cell)) (result i32)))
    (import "" "id" (func $id (param (ref null $bytes)) (result (ref null $bytes))))
    (import "" "text" (func $text (param (ref null $bytes)) (result (ref null $bytes))))
    (import "" "changed" (func $changed (param (ref null $mut)) (result (ref null $mut))))
    (import "" "pair" (func $pair (param (ref null $pair)) (result (ref null $pair))))
    (func (export "bulk") (param i32) (local (ref $words))
      local.get 0 array.new_default $words local.tee 1 call $words
      local.get 1 ref.eq i32.eqz if unreachable end)
    (func (export "run") (param i32)
      (local $cell (ref $cell))
      (local $ends i64) (local $parcel (ref $parcel)) (local $received (ref $parcel))
      (local $sent (ref $parcels)) (local $back (ref $parcels))
      (local $b (ref $bytes)) (local $p (ref $pair)) (local $m (ref $mut))
      (local $opt (ref $tagged)) (local $opts (ref $options))
      i32.const 1 local.get 0 struct.new $present local.tee $opt call $option
      local.get $opt ref.eq i32.eqz if unreachable end
      local.get $opt i32.const 0 struct.new $absent array.new_fixed $options 2
      local.tee $opts call $options local.get $opts ref.eq i32.eqz if unreachable end
      local.get 0 array.new_default $bytes local.tee $b call $id local.get $b
      ref.eq i32.eqz if unreachable end
      ;; A stream index belongs to the receiving component. Both ancestors
      ;; must be rebuilt, while the nested immutable byte array keeps identity.
      local.get $b call $new local.tee $ends i32.wrap_i64 struct.new $parcel
      local.tee $parcel array.new_fixed $parcels 1 local.tee $sent
      call $pass local.tee $back local.get $sent ref.eq if unreachable end
      local.get $back i32.const 0 array.get $parcels local.tee $received
      local.get $parcel ref.eq if unreachable end
      local.get $received struct.get $parcel 0 local.get $b ref.eq i32.eqz if unreachable end
      local.get $received struct.get $parcel 1 call $drop-r
      local.get $ends i64.const 32 i64.shr_u i32.wrap_i64 call $drop-w
      local.get $b struct.new_default $cell local.tee $cell call $complete
      i32.const 2 i32.ne if unreachable end
      local.get $cell struct.get $cell 0 local.get $b ref.eq i32.eqz if unreachable end
      local.get $b call $text local.get $b ref.eq i32.eqz if unreachable end
      local.get $b i32.const 11 struct.new $pair local.tee $p call $pair
      local.get $p ref.eq i32.eqz if unreachable end
      i32.const 1 array.new_default $mut local.tee $m call $changed
      local.get $m ref.eq if unreachable end
      local.get $m i32.const 0 array.get_u $mut if unreachable end)
    (func (export "invalid")
      i32.const 255 array.new_fixed $bytes 1 call $text drop))
  (core instance $m (instantiate $m (with "" (instance $api))))
  (func (export "bulk") (param "n" u32) (canon lift (core func $m "bulk")))
  (func (export "run") (param "n" u32) (canon lift (core func $m "run")))
  (func (export "invalid") (canon lift (core func $m "invalid"))))
