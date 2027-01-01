use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("igata-{label}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn check(name: &str, driver: &str) {
    let tmp = Temp::new(name);
    let dir = &tmp.0;
    igata::compile(&Path::new("tests/guests").join(format!("{name}.wat")), dir).unwrap();
    fs::write(dir.join("src/main.rs"), driver).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn core_proposals() {
    check("proposals", include_str!("fixtures/proposals.in"));
}
#[test]
fn wide_integer_operations_preserve_the_surrounding_stack() {
    let tmp = Temp::new("wide-limb-oracle");
    let input = tmp.0.join("op.wat");
    let out = tmp.0.join("guest");
    fs::write(
        &input,
        r#"(module
          (func (export "add") (param i64 i64 i64 i64 i64) (result i64 i64 i64 i64)
            local.get 0
            local.get 1 local.get 2 local.get 3 local.get 4 i64.add128
            local.get 2)
          (func (export "sub") (param i64 i64 i64 i64 i64) (result i64 i64 i64 i64)
            local.get 0
            local.get 1 local.get 2 local.get 3 local.get 4 i64.sub128
            local.get 2)
          (func (export "umul") (param i64 i64 i64) (result i64 i64 i64 i64)
            local.get 0 local.get 1 local.get 2 i64.mul_wide_u local.get 1)
          (func (export "smul") (param i64 i64 i64) (result i64 i64 i64 i64)
            local.get 0 local.get 1 local.get 2 i64.mul_wide_s local.get 1))"#,
    )
    .unwrap();
    igata::compile(&input, &out).unwrap();
    fs::write(
        out.join("src/main.rs"),
        r#"
        use igata_guest::{Instance, Limits};

        // Schoolbook base-2^16 multiplication. Even the busiest column fits in u64.
        fn word_product(a: u64, b: u64) -> (u64, u64) {
            const MASK: u64 = 0xffff;
            let mut columns = [0u64; 8];
            for i in 0..4 {
                for j in 0..4 {
                    columns[i + j] += ((a >> (16 * i)) & MASK) * ((b >> (16 * j)) & MASK);
                }
            }
            for i in 0..7 {
                let carry = columns[i] >> 16;
                columns[i] &= MASK;
                columns[i + 1] += carry;
            }
            assert!(columns[7] <= MASK);
            let word = |i: usize| {
                columns[i] | (columns[i + 1] << 16) | (columns[i + 2] << 32) | (columns[i + 3] << 48)
            };
            (word(0), word(4))
        }

        fn signed_product(a: u64, b: u64) -> (u64, u64) {
            let magnitude = |x: u64| if x >> 63 == 0 { x } else { x.wrapping_neg() };
            let (lo, hi) = word_product(magnitude(a), magnitude(b));
            if (a ^ b) >> 63 == 0 {
                (lo, hi)
            } else {
                let neg_lo = lo.wrapping_neg();
                (neg_lo, (!hi).wrapping_add(u64::from(neg_lo == 0)))
            }
        }

        fn main() {
            let mut vm = Instance::new((), Limits::default()).unwrap();
            let limbs = [0u64, 1, 0x8000_0000_0000_002d, u64::MAX];
            let sentinel = 0x3157_2468_abc0_fed9u64;
            for al in limbs {
                for ah in limbs {
                    for bl in limbs {
                        for bh in limbs {
                            let args = [sentinel, al, ah, bl, bh];
                            // Independent word-wise oracle: never pack the inputs into u128.
                            let (lo, carry) = al.overflowing_add(bl);
                            let hi = ah.wrapping_add(bh).wrapping_add(u64::from(carry));
                            assert_eq!(vm.invoke("add", &args), Ok(vec![sentinel, lo, hi, ah]));
                            let (lo, borrow) = al.overflowing_sub(bl);
                            let hi = ah.wrapping_sub(bh).wrapping_sub(u64::from(borrow));
                            assert_eq!(vm.invoke("sub", &args), Ok(vec![sentinel, lo, hi, ah]));
                        }
                    }
                }
            }
            let factors = [
                0u64, 1, u64::MAX, i64::MAX as u64, i64::MIN as u64, 0xffff,
                0x1_0000, 0xffff_ffff, 0x1_0000_0001, 0xfedc_ba98_7654_3210,
            ];
            for a in factors {
                for b in factors {
                    let args = [sentinel, a, b];
                    for (op, (lo, hi)) in [
                        ("umul", word_product(a, b)), ("smul", signed_product(a, b)),
                    ] {
                        assert_eq!(vm.invoke(op, &args), Ok(vec![sentinel, lo, hi, a]), "{op} {a:x} {b:x}");
                    }
                }
            }
        }
        "#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(&out)
            .env("CARGO_PROFILE_DEV_PANIC", "abort")
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn shared_entities() {
    check("entities", include_str!("fixtures/entities.in"));
}
#[test]
fn relaxed_validation_is_explicit_and_checks_dead_immediates() {
    let tmp = Temp::new("dead");
    let p = tmp.0.join("guest.wat");
    let options = igata::Options {
        relaxed_dead_code: true,
        ..Default::default()
    };
    let out = tmp.0.join("output");
    fs::write(
        &p,
        r#"(module (func (export "ok") (param i32) (result i32)
 local.get 0 if (result i32)
   unreachable i32.const 0 f64.sqrt drop block f64.const 0 ref.is_null end
 else i32.const 7 end))"#,
    )
    .unwrap();
    assert!(igata::compile(&p, &out).is_err());
    igata::generate(&p, &out, &options).unwrap();
    fs::write(
        out.join("src/main.rs"),
        r#"use igata_guest::{Instance,Limits,Trap};fn main(){
 let mut g=Instance::new((),Limits::default()).unwrap();
 assert_eq!(g.export_ok(0),Ok(7));
 assert_eq!(g.export_ok(1),Err(Trap::Unreachable));
 }"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(&out)
            .status()
            .unwrap()
            .success()
    );
    for bad in [
        "unreachable local.get 999",
        "unreachable call 999",
        "i32.const 0 f64.sqrt drop",
        "i32.const 0 if unreachable else i64.const 1 f64.sqrt drop end",
    ] {
        fs::write(&p, format!(r#"(module (func (export "bad") {bad}))"#)).unwrap();
        assert!(igata::generate(&p, &out, &options).is_err(), "{bad}");
    }
}

#[test]
fn generated_bodies_relax_only_dead_operands_and_reset_on_sibling_arms() {
    let tmp = Temp::new("dead-runtime");
    let p = tmp.0.join("guest.wat");
    fs::write(
        &p,
        r#"(module (type $t (func (param i32) (result i32))) (memory 1)
            (tag $toss) (env $e (tag $toss))
            (func (export "run") (param i32 i32) (result i32)
                local.get 0 i32.const 0 local.get 1 func.new 0 $t $e call_ref $t))"#,
    )
    .unwrap();
    for relaxed in [false, true] {
        let out = tmp.0.join(if relaxed { "relaxed" } else { "strict" });
        igata::generate(
            &p,
            &out,
            &igata::Options {
                relaxed_dead_code: relaxed,
                split_crates: 2,
                ..Default::default()
            },
        )
        .unwrap();
        let driver = r#"use igata_guest::{Instance,Limits,Trap};
        fn main(){
            let mut g=Instance::new((),Limits::default()).unwrap();
            let mut run=|x, code:&[u8]| {
                g.rt.memory[..code.len()].copy_from_slice(code);
                g.export_run(x,code.len() as i32)
            };
            let bad=Err(Trap::Unreachable);
            // i32.const followed by f64.sqrt, then i64.const ref.is_null
            // inside an inner block. Both occur after unreachable.
            let nested=[0,32,0,4,127,0,65,0,159,26,2,64,66,0,209,11,5,65,7,11,11];
            assert_eq!(run(0,&nested),if RELAXED {Ok(7)} else {bad});
            assert_eq!(run(1,&nested),bad);
            // A missing value in a dead frame can be anything. Once a
            // reference operation has consumed it, the result is a ref.
            let ref_ok=[0,32,0,4,127,0,212,209,26,5,65,7,11,11];
            assert_eq!(run(0,&ref_ok),Ok(7));
            for bytes in [
                &[0,32,0,4,127,0,212,69,26,5,65,7,11,11][..],
                &[0,32,0,4,127,0,213,0,69,26,26,5,65,7,11,11],
                &[0,32,0,4,127,0,212,65,0,65,0,27,26,5,65,7,11,11],
            ] {
                assert_eq!(run(0,bytes),if RELAXED {Ok(7)} else {bad});
            }
            let thrown=[0,6,127,8,0,65,0,159,25,65,11,11,11];
            assert_eq!(run(0,&thrown),if RELAXED {Ok(11)} else {bad});
            for code in [
                // Bad local, function, tag and branch immediates in dead code.
                &[0,32,0,4,127,0,32,1,5,65,7,11,11][..],
                &[0,32,0,4,127,0,16,0,5,65,7,11,11],
                &[0,32,0,4,127,0,8,1,5,65,7,11,11],
                &[0,32,0,4,127,0,12,2,5,65,7,11,11],
                // Reachable else, catch_all and enclosing arm.
                &[0,32,0,4,127,0,5,66,7,11,11],
                &[0,6,127,8,0,25,66,7,11,11],
                &[0,32,0,4,64,0,11,66,7,11],
            ] {
                assert_eq!(run(0,code),bad,"{code:x?}");
            }
        }"#;
        fs::write(
            out.join("src/main.rs"),
            driver.replace("RELAXED", &relaxed.to_string()),
        )
        .unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--offline", "--quiet", "-j1"])
                .current_dir(&out)
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn directed_rounding() {
    check("rounding", include_str!("fixtures/rounding.in"));
}

#[test]
fn more_constructors() {
    check("constructors", include_str!("fixtures/constructors.in"));
}

#[test]
fn string_views() {
    check("stringref", include_str!("fixtures/stringref.in"));
}

#[test]
fn flexible_vectors() {
    check("flex", include_str!("fixtures/flex.in"));
}

#[test]
fn language_profiles_filter_advisory_hints_at_installation() {
    let temp = Temp::new("profile-hints");
    let input = temp.0.join("hints.wat");
    fs::write(
        &input,
        r#"(module
        (type $t (func (result i32))) (memory 1) (env $e)
        (data $code_ok "\00\41\2a\0b")
        (data $code_float "\00\43\00\00\00\00\1a\41\07\0b")
        (data $code_simd "\00\41\00\fd\0f\1a\41\08\0b")
        (data $code_pause "\00\fe\04\41\09\0b")
        (data $code_half "\00\43\00\00\00\00\fd\a0\02\1a\41\0a\0b")
        (data $code_round "\00\43\00\00\00\00\fc\80\01\1a\41\0b\0b")
        (data $code_shared "\00\d0\65\6c\1a\41\0c\0b")
        (data $code_shared_select "\00\d0\65\6c\d0\65\6c\41\00\1c\01\65\6c\1a\41\0d\0b")
        (func (export "run") (param i32) (result i32)
          i32.const 0 local.get 0 func.new 0 $t $e call_ref $t))"#,
    )
    .unwrap();
    for profile in ["scalar", "deterministic", "full"] {
        let out = temp.0.join(profile);
        igata::generate(
            &input,
            &out,
            &igata::Options {
                wasm_profile: profile.into(),
                ..Default::default()
            },
        )
        .unwrap();
        let driver = r#"use igata_guest::{Instance, Limits, Trap};
        fn main() {
            let mut g = Instance::new((), Limits::default()).unwrap();
            let scalar = "PROFILE" == "scalar";
            let deterministic = "PROFILE" == "deterministic";
            for (bytes, value, allowed) in [
                (&[0,65,42,11][..], 42, true),
                (&[0,67,0,0,0,0,26,65,7,11], 7, !deterministic),
                (&[0,65,0,253,15,26,65,8,11], 8, !scalar),
                (&[0,254,4,65,9,11], 9, !deterministic),
                (&[0,67,0,0,0,0,253,160,2,26,65,10,11], 10, !scalar && !deterministic),
                (&[0,67,0,0,0,0,252,128,1,26,65,11,11], 11, !deterministic),
                (&[0,208,101,108,26,65,12,11], 12, !deterministic),
                (&[0,208,101,108,208,101,108,65,0,28,1,101,108,26,65,13,11], 13, !deterministic),
            ] {
                let expected = if allowed { Ok(value) } else { Err(Trap::Unreachable) };
                g.rt.memory[..bytes.len()].copy_from_slice(bytes);
                assert_eq!(g.export_run(bytes.len() as i32),expected,"hint {value}");
                // Insert a nop so this call cannot match the precompiled body.
                g.rt.memory[2..=bytes.len()].copy_from_slice(&bytes[1..]);
                g.rt.memory[1] = 1;
                assert_eq!(g.export_run(bytes.len() as i32 + 1),expected,"fallback {value}");
            }
        }"#;
        fs::write(out.join("src/main.rs"), driver.replace("PROFILE", profile)).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--offline", "--quiet", "-j1"])
                .current_dir(&out)
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn language_profiles() {
    let tmp = Temp::new("language");
    for (i, (profile, body, valid)) in [
        ("full", "v128.const i64x2 0 0 drop", true),
        ("scalar", "v128.const i64x2 0 0 drop", false),
        ("scalar", "f32.const 0 drop", true),
        ("deterministic", "f32.const 0 drop", false),
        ("deterministic", "i64.const 0 drop", true),
        ("deterministic", "f32.const 2 f32.sqrt_ceil drop", false),
        ("invalid", "nop", false),
    ]
    .into_iter()
    .enumerate()
    {
        let path = tmp.0.join("profile.wat");
        fs::write(&path, format!("(module (func {body}))")).unwrap();
        let opts = igata::Options {
            wasm_profile: profile.into(),
            ..Default::default()
        };
        assert_eq!(
            igata::generate(&path, &tmp.0.join(i.to_string()), &opts).is_ok(),
            valid,
            "{profile} / {body}"
        );
    }
}

#[test]
fn frozen_cycles() {
    check("freeze", include_str!("fixtures/freeze.in"));
}

#[test]
fn named_type_linkage() {
    let tmp = Temp::new("linktypes");
    let path = tmp.0.join("client.wat");
    let output = tmp.0.join("out");
    let mut opts = igata::Options::default();
    fs::write(
        &path,
        r#"(module (import "records" "Record" (type $R (sub struct)))
      (global $s stringref (string.const "ok"))
      (func (export "accept") (param (ref null $R)) (result i32)
         global.get $s string.measure_wtf16 local.get 0 ref.is_null i32.add))"#,
    )
    .unwrap();
    assert!(igata::generate(&path, &output, &opts).is_err());
    for (layout, success) in [
        ("array i8", false),
        ("func", false),
        ("struct (field i32)", true),
        ("struct (field $key i32)", true),
        ("struct (field (ref null $Missing))", false),
        ("struct (field (ref null 0x0))", false),
        ("struct (field (ref null $X))", true),
    ] {
        opts.type_providers.insert(
            "records".into(),
            format!(r#"(module (type $X ({layout})) (export "Record" (type $X)))"#),
        );
        assert_eq!(igata::generate(&path, &output, &opts).is_ok(), success);
    }
    fs::write(output.join("src/main.rs"),r#"use igata_guest::{Instance,Limits};
    fn main(){let mut m=Instance::new((),Limits::default()).unwrap();assert_eq!(m.invoke("accept",&[u64::MAX]).unwrap(),vec![3]);}"#).unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet"])
            .current_dir(output)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn function_environments() {
    check("environment", include_str!("fixtures/environment.in"));
}

#[test]
fn function_environments_numeric_and_memory_bindings() {
    check(
        "environment_numeric",
        include_str!("fixtures/environment_numeric.in"),
    );
}

#[test]
fn function_environments_simd_and_threads() {
    check(
        "environment_simd",
        include_str!("fixtures/environment_simd.in"),
    );
}

#[test]
fn global_literals_are_charged_before_start_without_body_intrinsics() {
    check(
        "string_globals",
        r#"use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut limits = Limits { max_stack_values: 3, ..Default::default() };
    assert!(matches!(Instance::new((), limits.clone()), Err(Trap::ResourceLimitExceeded)));
    limits.max_stack_values = 4;
    let mut guest = Instance::new((), limits).unwrap();
    assert_eq!(guest.export_present(), Ok(1));
}"#,
    );
}

#[test]
fn composed_text_extensions_preserve_helper_ids() {
    check(
        "composed",
        r#"use igata_guest::{Instance, Limits};
fn main() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    assert_eq!(guest.export_mixed(), Ok((38, 17, 7, 2, 32, 0x3fb504f4, 3)));
}"#,
    );
}

#[test]
fn ordered_global_freezing() {
    check(
        "phases",
        r#"use igata_guest::{Instance, Limits, Trap};
fn main() {
    let mut guest = Instance::new((), Limits::default()).unwrap();
    assert_eq!(guest.export_inspect(), Ok(42));
    assert_eq!(guest.export_stale(), Err(Trap::Unreachable));
}"#,
    );
    let tmp = Temp::new("phase-invalid");
    let path = tmp.0.join("input.wat");
    let guest = include_str!("guests/phases.wat");
    for bad in [
        guest.replace("(phase 2) (result", "(phase 1) (result"),
        guest.replace("(start $first (phase 0))", "(start $first (phase 1))"),
        guest.replace("global.get $second", "global.set $second"),
        guest.replace("i32.const 41", "call $middle i32.const 41"),
        guest.replace("$h (phase 1)", "$h (phase 0)"),
        guest.replace("$middle (phase 1)\n", "$middle (phase 0)\n"),
        "(module (func $a (phase 0))) (module (func $b))".into(),
        "(module (memory (phase 0) 1))".into(),
        guest.replace("(freeze $h)", "(freeze $g)"),
        guest.replace("(ref.null $source)", "(ref.func $inspect)"),
        "(module (func $a (phase 0) (result i32) i32.const 1)
         (func $b (phase 1) (param i32)) (start $a (phase 0)) (start $b (phase 1)))"
            .into(),
        r#"(module (func $f (import "host" "f") (phase 0)))"#.into(),
    ] {
        fs::write(&path, bad).unwrap();
        assert!(igata::compile(&path, &tmp.0.join("out")).is_err());
    }
}

#[test]
fn type_imports_never_create_callable_validation_functions() {
    let dir = Temp::new("type-index");
    let path = dir.0.join("client.wat");
    let mut opts = igata::Options::default();
    opts.type_providers.insert(
        "types".into(),
        r#"(module (type $x (struct)) (export "x" (type $x)))"#.into(),
    );
    fs::write(
        &path,
        r#"(module (import "types" "x" (type $t (sub struct))) (export "leak" (func 0)))"#,
    )
    .unwrap();
    assert!(igata::generate(&path, &dir.0.join("out"), &opts).is_err());
}

#[test]
fn imported_bounds_and_named_field_scopes() {
    let dir = Temp::new("type-scope");
    let path = dir.0.join("client.wat");
    let mut opts = igata::Options::default();
    for (layout, bound, use_site, valid) in [
        ("func (param $p i32)", "", "", false),
        ("func (param $p i32)", "(sub func)", "", true),
        ("struct", "(sub eq)", "", true),
        ("struct (field $y (ref null $y))", "", "", false),
        (
            "struct (field $x (ref null $x))",
            "",
            "(func (param (ref $t)) local.get 0 struct.get $t $x drop)",
            true,
        ),
    ] {
        opts.type_providers.insert(
            "types".into(),
            format!(r#"(module (type $x ({layout})) (export "x" (type $x)))"#),
        );
        fs::write(
            &path,
            format!(r#"(module (import "types" "x" (type $t {bound})) {use_site})"#),
        )
        .unwrap();
        let result = igata::generate(&path, &dir.0.join("out"), &opts);
        assert_eq!(result.is_ok(), valid, "{layout}");
    }
}

#[test]
fn function_environments_decode_without_candidate_hints() {
    // Execute the same inputs, traps and guest-agent assertions with the AOT
    // names removed. The generator has no precompiled targets here.
    for (fixture, driver) in [
        ("environment", include_str!("fixtures/environment.in")),
        ("environment_gc", include_str!("fixtures/environment_gc.in")),
        (
            "environment_exact",
            include_str!("fixtures/environment_exact.in"),
        ),
        (
            "environment_phase",
            include_str!("fixtures/environment_phase.in"),
        ),
        (
            "environment_cont",
            include_str!("fixtures/environment_cont.in"),
        ),
        (
            "environment_bindings",
            include_str!("fixtures/environment_bindings.in"),
        ),
        (
            "environment_numeric",
            include_str!("fixtures/environment_numeric.in"),
        ),
        (
            "environment_simd",
            include_str!("fixtures/environment_simd.in"),
        ),
    ] {
        let t = Temp::new("env-fallback");
        let src = t.0.join("input.wat");
        let out = t.0.join("generated");
        let text = fs::read_to_string(format!("tests/guests/{fixture}.wat")).unwrap();
        fs::write(&src, text.replace("$code_", "$opaque_")).unwrap();
        igata::generate(
            &src,
            &out,
            &igata::Options {
                split_crates: 3,
                ..Default::default()
            },
        )
        .unwrap();
        fs::write(out.join("src/main.rs"), driver).unwrap();
        assert!(
            Command::new(env!("CARGO"))
                .args(["run", "--quiet", "--offline", "-j1"])
                .env("CARGO_PROFILE_DEV_PANIC", "abort")
                .current_dir(&out)
                .status()
                .unwrap()
                .success(),
            "{fixture}"
        );
    }
}

#[test]
fn function_environments_validate_snapshot_and_resume_new_bodies() {
    check(
        "environment_live",
        include_str!("fixtures/environment_live.in"),
    );
}

#[test]
fn function_environments_rebind_types_tables_and_tags() {
    check(
        "environment_bindings",
        include_str!("fixtures/environment_bindings.in"),
    );
}

#[test]
fn function_environments_snapshot_shared_code_before_validation() {
    check(
        "environment_shared",
        include_str!("fixtures/environment_shared.in"),
    );
}

#[test]
fn function_environments_preserve_exact_imports_and_covariant_results() {
    check(
        "environment_exact",
        include_str!("fixtures/environment_exact.in"),
    );
}

#[test]
fn function_environments_trace_gc_and_call_typed_references() {
    check("environment_gc", include_str!("fixtures/environment_gc.in"));
}

#[test]
fn function_environments_switch_between_translated_and_runtime_bodies() {
    check(
        "environment_cont",
        include_str!("fixtures/environment_cont.in"),
    );
}

#[test]
fn function_environments_obey_phase_boundaries() {
    check(
        "environment_phase",
        include_str!("fixtures/environment_phase.in"),
    );
}

#[test]
fn sorted_environment_candidates_match_exactly_at_the_page_boundary() {
    let temp = Temp::new("hint-index");
    let mut module = String::from(
        r#"(module (type $t (func (result i32))) (memory 1) (env $e)
           (func (export "run") (param i32 i32) (result i32)
             local.get 0 local.get 1 func.new 0 $t $e call_ref $t)"#,
    );
    // More syntactic occurrences than the specialization budget. They
    // must still share one descriptor and all 64 candidates.
    for i in 0..64 {
        module.push_str(&format!(
            r#"(func (export "also{i}") (param i32 i32) (result i32)
                 local.get 0 local.get 1 func.new 0 $t $e call_ref $t)"#
        ));
    }
    for n in (0..64).rev() {
        module.push_str(&format!(
            r#"(data $code_{n} "\00{}\41\{n:02x}\0b")"#,
            "\\01".repeat(128)
        ));
    }
    module.push(')');
    let input = temp.0.join("hints.wat");
    fs::write(&input, module).unwrap();
    let out = temp.0.join("out");
    igata::compile(&input, &out).unwrap();
    let source = fs::read_to_string(out.join("src/lib.rs")).unwrap();
    assert_eq!(source.matches("pub static IGATA_DYNAMIC_SITE_").count(), 1);
    fs::write(
        out.join("src/main.rs"),
        r#"use igata_guest::{Instance,Limits,Trap};
        fn main(){
            // Decoding even three of these long hints would exceed this budget.
            let mut g=Instance::new((),Limits { max_stack_values: 384, ..Limits::default() }).unwrap();
            let a=65536-132;
            g.rt.memory[a]=0;
            g.rt.memory[a+1..a+129].fill(1);
            g.rt.memory[a+129]=65;
            g.rt.memory[a+131]=11;
            for i in 0..64 {
                let n=(i*17+7)%64;
                g.rt.memory[a+130]=n as u8;
                assert_eq!(g.export_run(a as i32,132),Ok(n as i32));
            }
            assert_eq!(g.export_also63(a as i32,132),Ok(54));
            // Same length and shared prefix, first unseen constant.
            g.rt.memory[a+130]=127;
            assert_eq!(g.export_run(a as i32,132),Ok(-1));
            assert_eq!(g.export_run(a as i32,131),Err(Trap::Unreachable));
            assert_eq!(g.export_run(a as i32+1,132),Err(Trap::MemoryOutOfBounds));
        }"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--offline", "--quiet", "-j1"])
            .current_dir(&out)
            .status()
            .unwrap()
            .success()
    );
}
