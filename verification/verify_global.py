#!/usr/bin/env python3
"""Verify the emitted global set/get dispatcher with independent Wasm semantics."""
from __future__ import annotations
import argparse
import json
import pathlib
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from verify_chain import HERE, DISPATCH_SIG, digest, function_parts, replace_once
from verify_control import RUNTIME_PREFIX, tick_tail, run_verus

WAT = b'(module (global (mut i32) (i32.const 3)) (func (export "global_roundtrip") (param i32) (result i32) local.get 0 global.set 0 global.get 0))\n'
PREFIX = RUNTIME_PREFIX.replace(
    "pub globals: Vec<u64>,", "pub globals: Vec<u64>,\n    pub high_globals: Vec<u64>,"
).replace(
    "final(self).globals@ == old(self).globals@,",
    "final(self).globals@ == old(self).globals@,\n            final(self).high_globals@ == old(self).high_globals@,"
).replace(
    "Global { value: Value::I64(rt.globals@[i]), mutable: true }",
    "Global { value: if i == 0 { Value::I32(rt.globals@[i] as u32) } else { Value::I64(rt.globals@[i]) }, mutable: true }"
)

SPEC = """
pub open spec fn written_globals(before: Seq<u64>, raw: u64) -> Seq<u64> {
    before.update(0, raw)
}
pub open spec fn global_outcome(before: Seq<u64>, after: Seq<u64>,
    before_globals: Seq<u64>, after_globals: Seq<u64>,
    fuel: u64, remaining: u64, result: Result<Step, Trap>) -> bool
{
    if fuel < 3 {
        result == Err(Trap::FuelExhausted) && remaining == fuel
        && after == before && after_globals == before_globals
    } else if fuel == 3 {
        result == Err(Trap::FuelExhausted) && remaining == 0
        && after == seq![before[0], before[0]]
        && after_globals == written_globals(before_globals, before[0])
    } else {
        result == Ok(Step::Return) && remaining == fuel - 4
        && after == seq![before[0], before[0]]
        && after_globals == written_globals(before_globals, before[0])
    }
}
"""
CONTRACT = """
    requires old(x)@.len() == 2, pc == 0, old(rt).globals@.len() > 0,
    ensures
        final(hi)@ == old(hi)@,
        final(rt).high_globals@ == old(rt).high_globals@,
        final(rt).memory@ == old(rt).memory@,
        global_outcome(old(x)@, final(x)@, old(rt).globals@, final(rt).globals@,
            old(rt).limits.fuel, final(rt).limits.fuel, result),
"""
GHOST = """
let ghost entry = x@;
let ghost entry_hi = hi@;
let ghost entry_fuel = rt.limits.fuel;
let ghost entry_memory = rt.memory@;
let ghost entry_globals = rt.globals@;
let ghost entry_high_globals = rt.high_globals@;
"""
LOOP_ANNOTATION = """loop
    invariant
        entry == old(x)@,
        entry_hi == old(hi)@,
        entry_fuel == old(rt).limits.fuel,
        entry_memory == old(rt).memory@,
        entry_globals == old(rt).globals@,
        entry_high_globals == old(rt).high_globals@,
        entry.len() == 2, x@.len() == 2,
        hi@ == entry_hi, rt.memory@ == entry_memory,
        rt.high_globals@ == entry_high_globals,
        entry_globals.len() > 0, rt.globals@.len() == entry_globals.len(),
        pc == 0 || pc == 3,
        if pc == 0 {
            x@ == entry && rt.limits.fuel == entry_fuel
            && rt.globals@ == entry_globals
        } else {
            entry_fuel >= 3 && rt.limits.fuel == entry_fuel - 3
            && x@ == seq![entry[0], entry[0]]
            && rt.globals@ == written_globals(entry_globals, entry[0])
        },
    decreases if pc == 0 { 1nat } else { 0nat },
{"""
BRIDGE = """
pub fn verify_global(rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize)
    -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 2, old(rt).globals@.len() > 0,
    ensures
        global_outcome(old(x)@, final(x)@, old(rt).globals@, final(rt).globals@,
            old(rt).limits.fuel, final(rt).limits.fuel, result),
        final(hi)@ == old(hi)@,
        final(rt).high_globals@ == old(rt).high_globals@,
        old(rt).limits.fuel < 3 ==> model_store(final(rt)) == model_store(old(rt)),
        old(rt).limits.fuel >= 3 ==>
            wasm_global_roundtrip(raw_slot_i32(old(x)@[0]), model_store(old(rt)))
                == Transition::Return(seq![Value::I32(final(x)@[1] as u32)], model_store(final(rt))),
{
    let ghost raw = x@[0];
    let ghost store = model_store(rt);
    let ghost fuel = rt.limits.fuel;
    proof {
        lemma_raw_slot_i32(raw);
        lemma_wasm_global_roundtrip(raw_slot_i32(raw), store);
    }
    let result = f0(rt, x, hi, 0usize, base);
    proof {
        let after = model_store(rt);
        if fuel < 3 {
            assert(after.globals =~= store.globals);
            assert(after.memories =~= store.memories);
        } else {
            let updated = store.globals.update(0, Global {
                value: Value::I32(raw_slot_i32(raw)), ..store.globals[0]
            });
            assert(store.globals[0].mutable);
            assert(value_type(store.globals[0].value) == ValueType::I32);
            assert forall |i: int| 0 <= i < updated.len()
                implies #[trigger] after.globals[i] == updated[i] by {
                if i == 0 {
                    assert(rt.globals@[0] == raw);
                    assert(updated[0].value == Value::I32(raw_slot_i32(raw)));
                } else {
                    assert(rt.globals@[i] == old(rt).globals@[i]);
                }
            }
            assert(after.globals =~= updated);
            assert(after.memories =~= store.memories);
            assert(after == Store { globals: updated, ..store });
        }
    }
    result
}
"""

AFTER_COPY = """
proof {
    assert(x@[0] == entry[0]);
    assert(x@[1] == entry[0]);
    assert(x@ =~= seq![entry[0], entry[0]]);
}
"""

def annotate(body: str) -> str:
    if not body.startswith("{") or body.count("loop{") != 1:
        raise ValueError("unrecognized structured global dispatcher")
    annotated = replace_once("{" + GHOST + body[1:], "loop{", LOOP_ANNOTATION)
    annotated = replace_once(annotated, "return Ok(Step::Return);",
                             AFTER_COPY + "return Ok(Step::Return);")
    erased = replace_once(annotated, LOOP_ANNOTATION, "loop{")
    erased = replace_once(erased, AFTER_COPY, "")
    if "{" + erased[1+len(GHOST):] != body:
        raise ValueError("annotation erasure changed actual global body")
    return annotated

def overlay(signature: str, body: str, tail: str, wide: str) -> str:
    sig = signature.replace("->Result<Step,Trap>", "->(result: Result<Step, Trap>)", 1)
    return (PREFIX + "{\n" + tail + "\n}\n" + wide + "\n" + SPEC
            + sig + CONTRACT + annotate(body) + BRIDGE + "\n}\n")

def run(args, output):
    output.mkdir(parents=True, exist_ok=False)
    wat = output / "input.wat"
    wat.write_bytes(WAT)
    guest = output / "guest"
    subprocess.run([str(args.igata_bin), "compile", str(wat), "-o", str(guest)],
                   check=True, timeout=args.timeout)
    part_path = guest / "src/part0.rs"
    part = part_path.read_bytes()
    runtime_path = guest / "src/runtime.rs"
    runtime = runtime_path.read_bytes()
    library = (guest / "src/lib.rs").read_bytes()
    wide = re.findall(r"pub const WIDE:bool=false;", library.decode())
    if len(wide) != 1:
        raise ValueError("unsupported wide-slot configuration")
    wrapper, wrapper_body = function_parts(library.decode(),
        "pub fn export_global_roundtrip(&mut self,a0:i32)->Result<i32,Trap>")
    if wrapper_body != "{let v=self.execute(0,&[a0 as u32 as u64,])?;Ok(v[0] as i32)}":
        raise ValueError("unrecognized export ABI mapping")
    manifest = (guest / "Cargo.toml").read_bytes()
    signature, body = function_parts(part.decode(), DISPATCH_SIG)
    whole_tick, tail = tick_tail(runtime.decode())
    semantics = args.semantics.read_bytes()
    proof = output / "proof"
    proof.mkdir()
    (proof / "wasm_semantics.rs").write_bytes(semantics)
    results = {}
    for name, candidate in (
        ("positive", body),
        ("wrong_global", replace_once(body, "rt.globals[0]=x[1];", "rt.globals[0]=x[1]^1;")),
        ("wrong_fuel", replace_once(body, "rt.tick(3)?;", "rt.tick(2)?;")),
    ):
        path = proof / ("global_" + name + ".rs")
        source = overlay(signature, candidate, tail, wide[0])
        if annotate(candidate) not in source or tail not in source:
            raise RuntimeError("overlay lost actual dispatcher or fuel tail")
        path.write_text(source)
        results[name] = run_verus(args.verus, path, name != "positive", args.timeout)
        if name != "positive" and results[name]["verified"] != results["positive"]["verified"] - 1:
            raise RuntimeError("unexpected negative obligation count")
    if (part_path.read_bytes() != part or runtime_path.read_bytes() != runtime
        or (guest / "Cargo.toml").read_bytes() != manifest
        or (guest / "src/lib.rs").read_bytes() != library):
        raise RuntimeError("proof modified ordinary emitted output")
    evidence = {
        "scope": "actual global set/get dispatcher; global0 mutable i32 projection; exact no-polling native fuel tail",
        "native_runtime_polling_refinement": "unproved",
        "native_export_execute_link_refinement": "unproved",
        "input_wat_sha256": digest(WAT),
        "igata_binary_sha256": digest(args.igata_bin.read_bytes()),
        "emitted_part_sha256": digest(part),
        "emitted_dispatch_body_sha256": digest(body.encode()),
        "erased_ghost_sha256": digest(GHOST.encode()),
        "erased_loop_annotations_sha256": digest(LOOP_ANNOTATION.encode()),
        "erased_after_copy_sha256": digest(AFTER_COPY.encode()),
        "native_runtime_source_sha256": digest(runtime),
        "native_tick_body_sha256": digest(whole_tick.encode()),
        "proved_native_tick_tail_sha256": digest(tail.encode()),
        "ordinary_manifest_sha256": digest(manifest),
        "ordinary_library_sha256": digest(library),
        "native_export_wrapper_sha256": digest((wrapper + wrapper_body).encode()),
        "independent_semantics_sha256": digest(semantics),
        "verifier_version": subprocess.check_output([str(args.verus), "--version"], text=True).strip(),
        "results": results,
    }
    (output / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--igata-bin", type=pathlib.Path, required=True)
    parser.add_argument("--verus", type=pathlib.Path, required=True)
    parser.add_argument("--semantics", type=pathlib.Path, default=HERE / "wasm_semantics.rs")
    parser.add_argument("--output", type=pathlib.Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    args.igata_bin = args.igata_bin.resolve()
    args.verus = args.verus.resolve()
    args.semantics = args.semantics.resolve()
    if args.output:
        run(args, args.output.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="igata-global-proof-") as tmp:
            run(args, pathlib.Path(tmp) / "result")

if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"global proof failed: {error}", file=sys.stderr)
        raise SystemExit(1)
