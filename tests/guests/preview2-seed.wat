(component
  (import "wasi:random/insecure-seed@0.2.3" (instance $seeds
    (export "insecure-seed" (func (result (tuple u64 u64))))))
  (import "wasi:random/random@0.2.3" (instance $random
    (export "get-random-u64" (func (result u64)))))
  (import "wasi:random/insecure@0.2.3" (instance $insecure
    (export "get-insecure-random-u64" (func (result u64)))))
  (alias export $insecure "get-insecure-random-u64" (func $insecure))
  (alias export $seeds "insecure-seed" (func $seed))
  (alias export $random "get-random-u64" (func $secure))
  (core module $heap (memory (export "mem") 1))
  (core instance $heap (instantiate $heap))
  (alias core export $heap "mem" (core memory $mem))
  (core func $seed (canon lower (func $seed) (memory $mem)))
  (core func $secure (canon lower (func $secure)))
  (core func $insecure (canon lower (func $insecure)))
  (core instance $env
    (export "mem" (memory $mem))
    (export "seed" (func $seed))
    (export "insecure" (func $insecure))
    (export "secure" (func $secure)))
  (core module $guest
    (import "env" "mem" (memory 1))
    (import "env" "seed" (func $seed (param i32)))
    (import "env" "insecure" (func $insecure (result i64)))
    (import "env" "secure" (func $secure (result i64)))
    ;; A lowered tuple is written at the aligned caller-provided return pointer.
    (data (i32.const 15) "\a1")
    (data (i32.const 32) "\b2")
    (func (export "refresh") i32.const 16 call $seed)
    (func (export "first") (result i64) i32.const 16 i64.load)
    (func (export "second") (result i64) i32.const 24 i64.load)
    (func (export "guards") (result i32)
      i32.const 15 i32.load8_u i32.const 161 i32.eq
      i32.const 32 i32.load8_u i32.const 178 i32.eq i32.and)
    (func (export "insecure") (result i64) call $insecure)
    (func (export "secure") (result i64) call $secure))
  (core instance $guest (instantiate $guest (with "env" (instance $env))))
  (func (export "insecure") (result u64) (canon lift (core func $guest "insecure")))
  (func (export "refresh") (canon lift (core func $guest "refresh")))
  (func (export "first") (result u64) (canon lift (core func $guest "first")))
  (func (export "second") (result u64) (canon lift (core func $guest "second")))
  (func (export "guards") (result bool) (canon lift (core func $guest "guards")))
  (func (export "secure") (result u64) (canon lift (core func $guest "secure"))))
