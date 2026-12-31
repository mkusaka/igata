#!/usr/bin/env python3
"""Verify actual i32 binary leaf outputs with generated contracts.

The cut admits four nontrapping i32 binary operators. Their independent
semantics live in wasm_semantics.rs. No native Runtime refinement or
unsupported operator is certified by this runner.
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
from verify_chain import (
    HERE, digest, function_parts, replace_once, verify,
    LEAF_SIG, DISPATCH_SIG,
)

OPERATORS = {
    "add": ("I32Add", "i32_add"),
    "mul": ("I32Mul", "i32_mul"),
    "and": ("I32And", "i32_and"),
    "rotl": ("I32Rotl", "i32_rotl"),
}

# The contract is generated from the two-i32-argument function shape:
# two local.get instructions, a typed binary operator, and End. The
# independent opcode theorem establishes the source semantics. The slot
# and metering obligations are not inferred from optimized code.
LEAF_CONTRACT = """
    requires old(x)@.len() == 4,
    ensures binary_slots(old(x)@, final(x)@),
"""
DISPATCH_CONTRACT = """
    ensures
        final(hi)@ == old(hi)@,
        final(rt).memory@ == old(rt).memory@,
        final(rt).globals@ == old(rt).globals@,
        if old(x)@.len() != 4 {
            result == Err(Trap::StackOverflow)
                && final(x)@ == old(x)@
                && final(rt).fuel == old(rt).fuel
        } else if pc != 0 {
            result == Err(Trap::Unreachable)
                && final(x)@ == old(x)@
                && final(rt).fuel == old(rt).fuel
        } else if old(rt).fuel < 3 {
            result == Err(Trap::FuelExhausted)
                && final(x)@ == old(x)@
                && final(rt).fuel == old(rt).fuel
        } else if old(rt).fuel == 3 {
            result == Err(Trap::FuelExhausted)
                && binary_slots(old(x)@, final(x)@)
                && final(rt).fuel == 0
        } else {
            result == Ok(Step::Return)
                && binary_slots(old(x)@, final(x)@)
                && final(rt).fuel == old(rt).fuel - 4
        },
"""

SPEC = """
pub open spec fn binary_value(left: u64, right: u64) -> u32 {
    @SPEC_FUNCTION@(left as u32, right as u32)
}

pub open spec fn binary_slots(before: Seq<u64>, after: Seq<u64>) -> bool {
    after.len() == 4
    && after[0] == binary_value(before[0], before[1]) as u64
    && after[1] == before[1]
    && after[2] == binary_value(before[0], before[1]) as u64
    && after[3] == before[3]
}
"""

BRIDGE = """
// Consumers of this proof cut use the verified model and source relation.
// Native Runtime integration is a separate open refinement obligation.
pub fn verify_binary(
    rt: &mut Runtime, x: &mut [u64], hi: &mut [u64], base: usize
) -> (result: Result<Step, Trap>)
    requires old(x)@.len() == 4,
    ensures
        final(hi)@ == old(hi)@,
        model_store(final(rt)) == model_store(old(rt)),
        if old(rt).fuel < 3 {
            result == Err(Trap::FuelExhausted)
            && final(rt).fuel == old(rt).fuel
            && final(x)@ == old(x)@
        } else if old(rt).fuel == 3 {
            result == Err(Trap::FuelExhausted)
            && final(rt).fuel == 0
            && binary_slots(old(x)@, final(x)@)
        } else {
            result == Ok(Step::Return)
            && final(rt).fuel == old(rt).fuel - 4
            && binary_slots(old(x)@, final(x)@)
            && wasm_i32_binary(Instr::@INSTR@,
                raw_slot_i32(old(x)@[0]), raw_slot_i32(old(x)@[1]))
                == Some(final(x)@[0] as u32)
            && i32_binary_transition(Instr::@INSTR@,
                raw_slot_i32(old(x)@[0]), raw_slot_i32(old(x)@[1]),
                model_store(old(rt)))
                == Transition::Return(seq![Value::I32(final(x)@[0] as u32)],
                    model_store(final(rt)))
        },
{
    let ghost left = x@[0];
    let ghost right = x@[1];
    let ghost store = model_store(rt);
    proof {
        lemma_raw_slot_i32(left);
        lemma_raw_slot_i32(right);
        lemma_wasm_i32_binary(Instr::@INSTR@, raw_slot_i32(left), raw_slot_i32(right));
        lemma_i32_binary_transition(Instr::@INSTR@, raw_slot_i32(left), raw_slot_i32(right), store);
    }
    let result = f0(rt, x, hi, 0usize, base);
    proof { assert(model_store(rt) == store); }
    result
}
"""

def annotate_leaf(op: str, body: str) -> tuple[str, str]:
    # Some emitted expressions use an optimization at a wider width.
    # Insert only erased proof statements; stripping the inserted prefix
    # must recover the exact generated executable body.
    prefix = ""
    if op == "and":
        prefix = """let ghost left = x@[0];
let ghost right = x@[1];
proof {
    assert(((left & right) as u32) == ((left as u32) & (right as u32))) by (bit_vector);
}
"""
    if op == "rotl":
        prefix = """let ghost right = x@[1] as u32;
proof {
    assert(right % 32u32 == (right & 31u32)) by (bit_vector);
}
"""
    if not body.startswith("{"):
        raise ValueError("expected emitted leaf body")
    annotated = "{" + prefix + body[1:]
    if "{" + annotated[1 + len(prefix):] != body:
        raise ValueError("erasing the proof prefix did not preserve the body")
    return annotated, prefix


def make_overlay(base: str, op: str, leaf, dispatch) -> str:
    instruction, spec_function = OPERATORS[op]
    lsig, raw_leaf = leaf
    lbody, _ = annotate_leaf(op, raw_leaf)
    dsig, dbody = dispatch
    # Attach the actual signatures and byte-preserved bodies. Changing an
    # operation in the fixture changes its source-side generated contract.
    sig = dsig.replace("->Result<Step,Trap>", "->(result: Result<Step, Trap>)", 1)
    return (
        base
        + SPEC.replace("@SPEC_FUNCTION@", spec_function)
        + lsig + LEAF_CONTRACT + lbody
        + sig + DISPATCH_CONTRACT + dbody
        + BRIDGE.replace("@INSTR@", instruction)
        + "\n}\n"
    )


def wrong_value(body: str) -> str:
    assignments = list(re.finditer(r"x\[2\]=([^;]+);", body))
    if len(assignments) != 1:
        raise ValueError("unsupported emitted value assignment for negative control")
    match = assignments[0]
    return body[:match.start()] + "x[2]=(" + match.group(1) + ")^1;" + body[match.end():]


def fixture(op: str) -> bytes:
    return (
        f'(module (func (export "{op}") (param i32 i32) (result i32) '
        f'local.get 0 local.get 1 i32.{op}))\n'
    ).encode()


def run(args: argparse.Namespace, output: pathlib.Path) -> None:
    output.mkdir(parents=True, exist_ok=False)
    base = (HERE / "chain_template.rs").read_text().split("// @EMITTED_LEAF@", 1)[0]
    semantics = args.semantics.read_bytes()
    evidence = {
        "scope": "actual nontrapping i32 binary leaf/dispatcher; no-interruption runtime model",
        "native_runtime_refinement": "unproved",
        "igata_binary_sha256": digest(args.igata_bin.read_bytes()),
        "independent_semantics_sha256": digest(semantics),
        "verifier_version": subprocess.check_output([str(args.verus), "--version"], text=True).strip(),
        "verifier_flags": ["--crate-type", "lib", "--num-threads", "1", "--no-cheating"],
        "operators": {},
    }
    for op in args.op:
        case = output / op
        case.mkdir()
        wat = fixture(op)
        (case / "input.wat").write_bytes(wat)
        guest = case / "guest"
        subprocess.run(
            [str(args.igata_bin), "compile", str(case / "input.wat"), "-o", str(guest)],
            check=True, timeout=args.timeout,
        )
        parts = list((guest / "src").glob("part*.rs"))
        if len(parts) != 1:
            raise ValueError("expected one emitted part")
        part_data = parts[0].read_bytes()
        text = part_data.decode()
        leaf = function_parts(text, LEAF_SIG)
        dispatch = function_parts(text, DISPATCH_SIG)
        manifest = (guest / "Cargo.toml").read_bytes()
        proof = case / "proof"
        proof.mkdir()
        (proof / "wasm_semantics.rs").write_bytes(semantics)
        tests = {
            "positive": (leaf, dispatch, None),
            "wrong_value": ((leaf[0], wrong_value(leaf[1])), dispatch, "fn leaf0"),
            "wrong_fuel": (leaf, (dispatch[0],
                replace_once(dispatch[1], "rt.tick(3)?;", "rt.tick(2)?;")), "fn f0"),
        }
        results = {}
        for name, (actual_leaf, actual_dispatch, expected_bad) in tests.items():
            source = make_overlay(base, op, actual_leaf, actual_dispatch)
            annotated_leaf, prefix = annotate_leaf(op, actual_leaf[1])
            if annotated_leaf not in source or actual_dispatch[1] not in source:
                raise ValueError("overlay did not preserve body")
            file = proof / f"{op}_{name}.rs"
            file.write_text(source)
            results[name] = verify(args.verus, file, expected_bad, args.timeout)
            if expected_bad is not None and results[name]["verified"] != results["positive"]["verified"] - 1:
                raise RuntimeError("negative failure count is not exactly one obligation")
        if parts[0].read_bytes() != part_data or (guest / "Cargo.toml").read_bytes() != manifest:
            raise RuntimeError("proof modified ordinary generated source")
        evidence["operators"][op] = {
            "input_wat_sha256": digest(wat),
            "emitted_part_sha256": digest(part_data),
            "emitted_leaf_body_sha256": digest(leaf[1].encode()),
            "erased_proof_prefix_sha256": digest(annotate_leaf(op, leaf[1])[1].encode()),
            "emitted_dispatch_body_sha256": digest(dispatch[1].encode()),
            "ordinary_manifest_sha256": digest(manifest),
            "results": results,
        }
    (output / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--igata-bin", type=pathlib.Path, required=True)
    parser.add_argument("--verus", type=pathlib.Path, required=True)
    parser.add_argument("--semantics", type=pathlib.Path, default=HERE / "wasm_semantics.rs")
    parser.add_argument("--op", nargs="+", choices=OPERATORS, default=list(OPERATORS))
    parser.add_argument("--output", type=pathlib.Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    args.igata_bin = args.igata_bin.resolve()
    args.verus = args.verus.resolve()
    args.semantics = args.semantics.resolve()
    if args.output is not None:
        run(args, args.output.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="igata-i32-proof-") as temp:
            run(args, pathlib.Path(temp) / "result")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"i32 proof failed: {error}", file=sys.stderr)
        raise SystemExit(1)
