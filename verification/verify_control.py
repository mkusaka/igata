#!/usr/bin/env python3
"""Proof overlay for the actual structured br_if dispatcher.

Ghost snapshots and loop invariants are inserted at known emitted control
boundaries and stripped back to check exact original executable bytes.
Only the no-external-interruption fuel update is in the verified Runtime
projection; the actual host polling prefix remains a named open refinement.
"""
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

WAT = b'(module (func (export "branch") (param i32) (result i32) (block (result i32) i32.const 41 local.get 0 br_if 0 drop i32.const 7)))\n'
TICK_SIGNATURE = "pub fn tick(&mut self, cost: u64) -> Result<(), Trap>"
RUNTIME_PREFIX = """
use vstd::prelude::*;
mod wasm_semantics;
use wasm_semantics::*;
verus! {
pub enum Trap { StackOverflow, Unreachable, FuelExhausted }
pub enum Step { Return }

pub struct Limits { pub fuel: u64 }
pub struct Runtime {
    pub limits: Limits,
    pub memory: Vec<u8>,
    pub globals: Vec<u64>,
}
pub open spec fn model_store(rt: &Runtime) -> Store {
    Store {
        memories: seq![rt.memory@],
        globals: Seq::new(rt.globals@.len(), |i: int|
            Global { value: Value::I64(rt.globals@[i]), mutable: true }),
    }
}

impl Runtime {
    // The host cancel/deadline prefix of actual Runtime::tick is
    // out of scope; its deterministic fuel tail is copied verbatim.
    pub fn tick(&mut self, cost: u64) -> (result: Result<(), Trap>)
        ensures
            final(self).memory@ == old(self).memory@,
            final(self).globals@ == old(self).globals@,
            if old(self).limits.fuel >= cost {
                result == Ok(()) && final(self).limits.fuel == old(self).limits.fuel - cost
            } else {
                result == Err(Trap::FuelExhausted)
                    && final(self).limits.fuel == old(self).limits.fuel
            },
"""
BRANCH_SPEC = """
pub open spec fn taken(before: Seq<u64>) -> bool {
    before[0] as u32 != 0u32
}
pub open spec fn branch_value(before: Seq<u64>) -> u64 {
    if taken(before) { 41u64 } else { 7u64 }
}
pub open spec fn branch_cost(before: Seq<u64>) -> u64 {
    if taken(before) { 5u64 } else { 8u64 }
}
pub open spec fn partial_slots(before: Seq<u64>, after: Seq<u64>, choice: u64) -> bool {
    after.len() == 3 && after[0] == before[0] && after[1] == choice && after[2] == before[0]
}
pub open spec fn final_slots(before: Seq<u64>, after: Seq<u64>) -> bool {
    after.len() == 3 && after[0] == branch_value(before)
    && after[1] == branch_value(before) && after[2] == before[0]
}
pub open spec fn branch_outcome(before: Seq<u64>, after: Seq<u64>,
    fuel: u64, remaining: u64, result: Result<Step, Trap>) -> bool
{
    if fuel < 4 {
        result == Err(Trap::FuelExhausted) && remaining == fuel && after == before
    } else if !taken(before) && fuel < 7 {
        result == Err(Trap::FuelExhausted) && remaining == fuel - 4
        && partial_slots(before, after, 41u64)
    } else if fuel == branch_cost(before) - 1 {
        result == Err(Trap::FuelExhausted) && remaining == 0
        && partial_slots(before, after, branch_value(before))
    } else {
        result == Ok(Step::Return) && remaining == fuel - branch_cost(before)
        && final_slots(before, after)
    }
}
"""
CONTRACT = """
    requires old(x)@.len() == 3, pc == 0,
    ensures
        final(hi)@ == old(hi)@,
        final(rt).memory@ == old(rt).memory@,
        final(rt).globals@ == old(rt).globals@,
        branch_outcome(old(x)@, final(x)@, old(rt).limits.fuel,
            final(rt).limits.fuel, result),
"""
GHOST = """
let ghost entry = x@;
let ghost entry_hi = hi@;
let ghost entry_fuel = rt.limits.fuel;
let ghost entry_memory = rt.memory@;
let ghost entry_globals = rt.globals@;
"""
LOOP_ANNOTATION = """loop
    invariant
        entry == old(x)@,
        entry_hi == old(hi)@,
        entry_fuel == old(rt).limits.fuel,
        entry_memory == old(rt).memory@,
        entry_globals == old(rt).globals@,
        entry.len() == 3,
        x@.len() == 3,
        hi@ == entry_hi,
        rt.memory@ == entry_memory,
        rt.globals@ == entry_globals,
        pc == 0 || pc == 7,
        if pc == 0 {
            x@ == entry && rt.limits.fuel == entry_fuel
        } else {
            entry_fuel >= branch_cost(entry) - 1
            && rt.limits.fuel == entry_fuel - (branch_cost(entry) - 1)
            && partial_slots(entry, x@, branch_value(entry))
        },
    decreases if pc == 0 { 1nat } else { 0nat },
{"""
BRIDGE = """
pub fn verify_branch(rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize)
    -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 3,
    ensures
        model_store(final(rt)) == model_store(old(rt)),
        final(hi)@ == old(hi)@,
        branch_outcome(old(x)@, final(x)@, old(rt).limits.fuel,
            final(rt).limits.fuel, result),
        result == Ok(Step::Return) ==>
            wasm_br_if(raw_slot_i32(old(x)@[0])) == Some(final(x)@[0] as u32),
{
    let ghost raw = x@[0];
    let ghost store = model_store(rt);
    proof {
        lemma_raw_slot_i32(raw);
        lemma_wasm_br_if(raw_slot_i32(raw));
        lemma_br_if_transition(raw_slot_i32(raw), store);
    }
    let result = f0(rt, x, hi, 0usize, base);
    proof { assert(model_store(rt) == store); }
    result
}
"""


def tick_tail(runtime: str) -> tuple[str, str]:
    _, whole = function_parts(runtime, TICK_SIGNATURE)
    marker = "self.limits.fuel = self"
    if whole.count(marker) != 1:
        raise ValueError("unfamiliar runtime metering tail")
    index = whole.index(marker)
    # Preserve the actual checked_sub/error/Ok statements and closing brace.
    tail = whole[index:]
    if not all(token in tail for token in
               (".checked_sub(cost)", ".ok_or(Trap::FuelExhausted)?", "Ok(())")):
        raise ValueError("unfamiliar native deterministic fuel update")
    return whole, tail


def annotate(body: str) -> str:
    if not body.startswith("{") or body.count("loop{") != 1:
        raise ValueError("unrecognized structured branch dispatch")
    with_ghost = "{" + GHOST + body[1:]
    annotated = replace_once(with_ghost, "loop{", LOOP_ANNOTATION)
    erased = replace_once(annotated, LOOP_ANNOTATION, "loop{")
    if "{" + erased[1 + len(GHOST):] != body:
        raise ValueError("erased ghost/loop annotations change actual Rust body")
    return annotated


def make_overlay(signature: str, body: str, tail: str, wide: str) -> str:
    sig = signature.replace("->Result<Step,Trap>", "->(result: Result<Step, Trap>)", 1)
    return (RUNTIME_PREFIX + "{\n" + tail + "\n}\n"
            + wide + "\n" + BRANCH_SPEC + sig + CONTRACT
            + annotate(body) + BRIDGE + "\n}\n")


def run_verus(verus: pathlib.Path, path: pathlib.Path, negative: bool, timeout: int) -> dict:
    p = subprocess.run([str(verus), "--crate-type", "lib", "--num-threads", "1",
                        "--no-cheating", path.name], cwd=path.parent,
                       stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                       text=True, timeout=timeout, check=False)
    print(p.stdout, end="")
    path.with_suffix(".log").write_text(p.stdout)
    match = re.search(r"verification results:: (\d+) verified, (\d+) errors", p.stdout)
    if not match:
        raise RuntimeError("missing verification result")
    verified, errors = map(int, match.groups())
    if negative:
        # The inserted loop invariant may catch the deliberate mutation
        # earlier than the final function postcondition.
        expected = ("invariant not satisfied" in p.stdout
                    or "postcondition not satisfied" in p.stdout)
        if p.returncode != 1 or errors != 1 or not expected or path.name not in p.stdout:
            raise RuntimeError("negative did not reject its intended single proof function")
    elif p.returncode != 0 or errors != 0 or not verified:
        raise RuntimeError("positive branch proof failed")
    return {"exit": p.returncode, "verified": verified, "errors": errors,
            "log_sha256": digest(p.stdout.encode())}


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
    library = (guest / "src/lib.rs").read_text()
    wide_match = re.findall(r"pub const WIDE:bool=false;", library)
    if len(wide_match) != 1:
        raise ValueError("unsupported wide-slot configuration")
    guest_manifest = (guest / "Cargo.toml").read_bytes()
    signature, body = function_parts(part.decode(), DISPATCH_SIG)
    whole_tick, tail = tick_tail(runtime.decode())
    semantics = args.semantics.read_bytes()
    proof = output / "proof"
    proof.mkdir()
    (proof / "wasm_semantics.rs").write_bytes(semantics)
    results = {}
    for name, candidate in (
        ("positive", body),
        ("wrong_branch", replace_once(body, "x[1]=41u64;", "x[1]=42u64;")),
        ("wrong_fuel", replace_once(body, "rt.tick(4)?;", "rt.tick(3)?;")),
    ):
        source = make_overlay(signature, candidate, tail, wide_match[0])
        if annotate(candidate) not in source or tail not in source:
            raise RuntimeError("overlay lost exact body/tail")
        path = proof / ("branch_" + name + ".rs")
        path.write_text(source)
        results[name] = run_verus(args.verus, path, name != "positive", args.timeout)
        if name != "positive" and results[name]["verified"] != results["positive"]["verified"] - 1:
            raise RuntimeError("negative failure count differs from intended obligation")
    if part_path.read_bytes() != part or runtime_path.read_bytes() != runtime or (guest / "Cargo.toml").read_bytes() != guest_manifest:
        raise RuntimeError("proof modified ordinary output")
    evidence = {
        "scope": "actual branch dispatcher; erased loop invariant; exact deterministic native fuel tail in a no-interruption model",
        "native_runtime_polling_refinement": "unproved",
        "input_wat_sha256": digest(WAT),
        "igata_binary_sha256": digest(args.igata_bin.read_bytes()),
        "emitted_part_sha256": digest(part),
        "emitted_dispatch_body_sha256": digest(body.encode()),
        "erased_ghost_sha256": digest(GHOST.encode()),
        "erased_loop_annotations_sha256": digest(LOOP_ANNOTATION.encode()),
        "native_runtime_source_sha256": digest(runtime),
        "native_tick_body_sha256": digest(whole_tick.encode()),
        "proved_native_tick_tail_sha256": digest(tail.encode()),
        "ordinary_manifest_sha256": digest(guest_manifest),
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
        with tempfile.TemporaryDirectory(prefix="igata-branch-proof-") as tmp:
            run(args, pathlib.Path(tmp) / "result")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"branch proof failed: {error}", file=sys.stderr)
        raise SystemExit(1)
