#!/usr/bin/env python3
"""Proof overlay for the actual fuel-batched countdown dispatcher."""
from __future__ import annotations
import argparse
import json
import pathlib
import subprocess
import sys
import tempfile
sys.dont_write_bytecode = True
from verify_chain import HERE, DISPATCH_SIG, digest, function_parts, replace_once
from verify_control import RUNTIME_PREFIX, tick_tail, run_verus

WAT = b'(module (func (export "loop") (param i32) (result i32) (local i32) i32.const 0 local.set 1 block loop local.get 0 i32.eqz br_if 1 local.get 1 i32.const 1 i32.add local.set 1 local.get 0 i32.const 1 i32.sub local.set 0 br 0 end end local.get 1))\n'
SPEC = """
pub open spec fn total_cost(input: u32) -> int {
    9 + 12 * (input as int)
}
pub open spec fn final_count(entry: Seq<u64>, current: Seq<u64>) -> bool {
    current.len() == 4 && current[0] == entry[0] as u32 as u64
        && current[1] == entry[0] as u32 as u64
        && current[2] == entry[0] as u32 as u64
        && current[3] == entry[3]
}
pub open spec fn countdown_outcome(entry: Seq<u64>, current: Seq<u64>,
    fuel: u64, remaining: u64, result: Result<Step, Trap>) -> bool
{
    if fuel as int >= total_cost(entry[0] as u32) {
        result == Ok(Step::Return)
        && remaining as int == fuel as int - total_cost(entry[0] as u32)
        && final_count(entry, current)
    } else {
        result == Err(Trap::FuelExhausted)
        && remaining <= fuel
        && remaining < 9u64
    }
}
"""
CONTRACT = """
    requires old(x)@.len() == 4, pc == 0,
    ensures
        final(hi)@ == old(hi)@,
        model_store(final(rt)) == model_store(old(rt)),
        countdown_outcome(old(x)@, final(x)@, old(rt).limits.fuel,
            final(rt).limits.fuel, result),
"""
ENTRY_GHOST = """
let ghost entry = x@;
let ghost entry_hi = hi@;
let ghost fuel0 = rt.limits.fuel;
let ghost memory0 = rt.memory@;
let ghost globals0 = rt.globals@;
let ghost initial = x[0] as u32;
"""
OUTER = """loop
 invariant
    entry == old(x)@,
    entry_hi == old(hi)@,
    fuel0 == old(rt).limits.fuel,
    memory0 == old(rt).memory@,
    globals0 == old(rt).globals@,
    initial == entry[0] as u32,
    entry.len() == 4,
    x@.len() == 4,
    x@[3] == entry[3],
    hi@ == entry_hi,
    rt.memory@ == memory0,
    rt.globals@ == globals0,
    pc == 0 || pc == 4 || pc == 18 || pc == 19,
    if pc == 0 {
        x@ == entry && rt.limits.fuel == fuel0
    } else if pc == 4 {
        x@[1] as int + (x@[0] as u32) as int == initial as int
        && x@[1] <= u32::MAX as u64
        && fuel0 as int >= 4 + 12 * x@[1] as int
        && rt.limits.fuel as int == fuel0 as int - 4 - 12 * x@[1] as int
    } else if pc == 18 {
        x@[0] as u32 == 0u32
        && x@[1] == initial as u64
        && fuel0 as int >= 7 + 12 * initial as int
        && rt.limits.fuel as int == fuel0 as int - 7 - 12 * initial as int
    } else {
        x@[0] as u32 == 0u32
        && x@[1] == initial as u64
        && x@[2] == initial as u64
        && fuel0 as int >= 8 + 12 * initial as int
        && rt.limits.fuel as int == fuel0 as int - 8 - 12 * initial as int
    },
 decreases if pc == 0 { (3 * initial as int + 4) as nat }
    else if pc == 4 { (3 * (x@[0] as u32) as int + 3) as nat }
    else if pc == 18 { 2nat } else { 1nat },
{"""
EXTRA = "let extra=(x[0] as u32 as u64).wrapping_sub(1).min(63).min(rt.limits.fuel/12);"
BATCH_GHOST = """
let ghost batch_count = x@[1] as int;
let ghost batch_remaining = (x@[0] as u32) as int;
let ghost batch_fuel = rt.limits.fuel as int;
proof {
    assert(batch_remaining > 0);
    assert(extra <= 63u64);
    assert((extra as int) < batch_remaining);
    assert((extra as int) <= batch_fuel / 12);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(batch_fuel, 12);
    assert(0 <= batch_fuel % 12);
    assert(12 * (batch_fuel / 12) <= batch_fuel);
    assert(12 * (extra as int) <= 12 * (batch_fuel / 12));
    assert(12 * (extra as int) <= batch_fuel);
}
"""
INNER = """for _ in batch_iter: 0..=extra
 invariant
    entry == old(x)@,
    entry_hi == old(hi)@,
    fuel0 == old(rt).limits.fuel,
    memory0 == old(rt).memory@,
    globals0 == old(rt).globals@,
    entry.len() == 4,
    initial == entry[0] as u32,
    x@.len() == 4,
    x@[3] == entry[3],
    hi@ == entry_hi,
    rt.memory@ == memory0,
    rt.globals@ == globals0,
    pc == 4,
    batch_count >= 0,
    batch_remaining > extra as int,
    batch_count + batch_remaining == initial as int,
    batch_iter.seq().len() == extra as int + 1,
    0 <= batch_iter.index() <= batch_iter.seq().len(),
    x@[1] as int == batch_count + batch_iter.index(),
    (x@[0] as u32) as int == batch_remaining - batch_iter.index(),
    x@[1] <= u32::MAX as u64,
    fuel0 as int >= 4 + 12 * (batch_count + extra as int + 1),
    rt.limits.fuel as int == fuel0 as int - 4 - 12 * (batch_count + extra as int + 1),
{"""
ITER_GHOST = """
proof {
    assert(batch_iter.index() <= extra as int);
    assert(x@[0] as u32 > 0u32);
    assert(x@[1] < u32::MAX as u64);
}
"""
BRIDGE = """
pub fn verify_countdown(rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize)
    -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 4,
    ensures
        model_store(final(rt)) == model_store(old(rt)),
        final(hi)@ == old(hi)@,
        countdown_outcome(old(x)@, final(x)@, old(rt).limits.fuel,
            final(rt).limits.fuel, result),
        result == Ok(Step::Return) ==>
            wasm_countdown(raw_slot_i32(old(x)@[0])) == Some(final(x)@[0] as u32),
{
    let ghost raw = x@[0];
    proof {
        lemma_raw_slot_i32(raw);
        lemma_wasm_countdown(raw_slot_i32(raw));
    }
    f0(rt, x, hi, 0usize, base)
}
"""


def annotate(body):
    if not body.startswith("{") or body.count("loop{") != 1:
        raise ValueError("unexpected countdown dispatcher")
    annotated = "{" + ENTRY_GHOST + body[1:]
    annotated = replace_once(annotated, "loop{", OUTER)
    annotated = replace_once(annotated, EXTRA, EXTRA + BATCH_GHOST)
    annotated = replace_once(annotated, "for _ in 0..=extra{", INNER + ITER_GHOST)
    erased = replace_once(annotated, INNER + ITER_GHOST, "for _ in 0..=extra{")
    erased = replace_once(erased, EXTRA + BATCH_GHOST, EXTRA)
    erased = replace_once(erased, OUTER, "loop{")
    if "{" + erased[1 + len(ENTRY_GHOST):] != body:
        raise ValueError("proof erasure did not recover exact body")
    return annotated


def overlay(sig, body, tail, wide):
    named = sig.replace("->Result<Step,Trap>", "->(result: Result<Step, Trap>)", 1)
    return RUNTIME_PREFIX + "{\n" + tail + "\n}\n" + wide + "\n" + SPEC + named + CONTRACT + annotate(body) + BRIDGE + "\n}\n"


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
    manifest = (guest / "Cargo.toml").read_bytes()
    wide = (guest / "src/lib.rs").read_text().count("pub const WIDE:bool=false;")
    if wide != 1:
        raise ValueError("unsupported wide-slot layout")
    signature, body = function_parts(part.decode(), DISPATCH_SIG)
    whole, tail = tick_tail(runtime.decode())
    semantics = args.semantics.read_bytes()
    proof = output / "proof"
    proof.mkdir()
    (proof / "wasm_semantics.rs").write_bytes(semantics)
    results = {}
    for name, actual in (
        ("positive", body),
        ("wrong_counter", replace_once(body, "wrapping_add(1u64 as u32)", "wrapping_add(2u64 as u32)")),
        ("wrong_batch_fuel", replace_once(body, "rt.limits.fuel-=extra*12;", "rt.limits.fuel-=extra*11;")),
    ):
        source = overlay(signature, actual, tail, "pub const WIDE:bool=false;")
        if annotate(actual) not in source or tail not in source:
            raise ValueError("lost actual emitted body")
        file = proof / ("countdown_" + name + ".rs")
        file.write_text(source)
        results[name] = run_verus(args.verus, file, name != "positive", args.timeout)
        if name != "positive" and results[name]["verified"] != results["positive"]["verified"] - 1:
            raise RuntimeError("negative failure count differs from intended one proof function")
    if part_path.read_bytes() != part or runtime_path.read_bytes() != runtime or (guest / "Cargo.toml").read_bytes() != manifest:
        raise RuntimeError("proof modified ordinary output")
    evidence = {
        "scope": "actual fuel-batched countdown, success fuel exact and failure remainder bounded; native Runtime polling refinement unproved",
        "input_wat_sha256": digest(WAT),
        "igata_binary_sha256": digest(args.igata_bin.read_bytes()),
        "emitted_part_sha256": digest(part),
        "emitted_dispatch_body_sha256": digest(body.encode()),
        "erased_outer_annotation_sha256": digest(OUTER.encode()),
        "erased_inner_annotation_sha256": digest(INNER.encode()),
        "native_runtime_source_sha256": digest(runtime),
        "native_tick_body_sha256": digest(whole.encode()),
        "proved_native_tick_tail_sha256": digest(tail.encode()),
        "ordinary_manifest_sha256": digest(manifest),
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
        with tempfile.TemporaryDirectory(prefix="igata-countdown-proof-") as tmp:
            run(args, pathlib.Path(tmp) / "result")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"countdown proof failed: {error}", file=sys.stderr)
        raise SystemExit(1)
