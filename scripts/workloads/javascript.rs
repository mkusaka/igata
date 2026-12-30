use igata_guest::{Instance, Limits, Trap, wasi::Wasi};

fn alloc(vm: &mut Instance<Wasi>, value: &str) -> i32 {
    let ptr = vm.export_malloc(value.len() as i32 + 1).unwrap();
    assert_ne!(ptr, 0);
    let start = ptr as usize;
    vm.rt.memory[start..start + value.len()].copy_from_slice(value.as_bytes());
    vm.rt.memory[start + value.len()] = 0;
    ptr
}

fn prepare(vm: &mut Instance<Wasi>, program: &str) -> [i32; 3] {
    let src = alloc(vm, program);
    let filename = alloc(vm, "test.js");
    let options = vm
        .export_QJS_CreateEvalOption(src, program.len() as i32, 0, 0, filename, 0)
        .unwrap();
    assert_ne!(options, 0);
    [options, src, filename]
}

fn check(vm: &mut Instance<Wasi>, ctx: i32, program: &str, expected: i32) {
    let [options, src, filename] = prepare(vm, program);
    let result = vm.export_QJS_Eval(ctx, options).unwrap();
    assert_eq!(vm.export_JS_HasException(ctx).unwrap(), 0);
    assert_eq!(vm.export_QJS_ToInt32(ctx, result).unwrap(), expected);
    vm.export_QJS_FreeValue(ctx, result).unwrap();
    for ptr in [options, src, filename] {
        vm.export_free(ptr).unwrap();
    }
}

#[test]
fn javascript_runtime() {
    let wasi = Wasi::builder()
        .clock(|_| Some(1_230_000_000))
        .random(|b| {
            b.fill(3);
            true
        })
        .build();
    let mut vm = Instance::new(
        wasi,
        Limits {
            fuel: 1_000_000_000,
            ..Limits::default()
        },
    )
    .unwrap();
    let runtime = vm.export_New_QJS(32 * 1024 * 1024, 0, 0, 0).unwrap();
    assert_ne!(runtime, 0);
    let ctx = vm.export_QJS_GetContext(runtime).unwrap();
    assert_ne!(ctx, 0);
    for (program, expected) in [
        ("6*7", 42),
        ("[1,2,3,4].reduce((a,b)=>a+b,0)", 10),
        (
            r#"(() => {try { throw new Error("x"); } catch(e){return e.message.length}})()"#,
            1,
        ),
        (r#"JSON.parse('{"x": 123}').x"#, 123),
    ] {
        check(&mut vm, ctx, program, expected);
    }

    // Include a live lexical environment in the checkpoint, then destroy
    // the branched JS runtime before resuming the original one.
    check(
        &mut vm,
        ctx,
        "globalThis.next = (() => { let x = 40; return () => ++x })(); next()",
        41,
    );
    let saved = vm.into_snapshot();
    // Stop a disposable branch inside the engine. Do not call the guest
    // allocator or destructors on a potentially incomplete interpreter state.
    let mut interrupted = saved.clone().into_instance();
    check(&mut interrupted, ctx, "next()", 42);
    let [options, ..] = prepare(
        &mut interrupted,
        "for (let i = 0; i < 100000; ++i) next();",
    );
    interrupted.rt.limits.fuel = 10_000;
    assert_eq!(
        interrupted.export_QJS_Eval(ctx, options),
        Err(Trap::FuelExhausted)
    );
    drop(interrupted);

    let mut branch = saved.clone().into_instance();
    check(&mut branch, ctx, "next() + next()", 85);
    branch.export_QJS_Free(runtime).unwrap();
    drop(branch);

    let mut vm = saved.into_instance();
    check(&mut vm, ctx, "next()", 42);
    vm.export_QJS_Free(runtime).unwrap();
}
