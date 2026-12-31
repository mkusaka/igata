#!/usr/bin/env python3
"""Verify exact const/local.get append fragments and projected pending invariants."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_optimizer_selector import digest, replace_once, source_pin, verify
from verify_optimizer_take import extract as extract_take

I32_PUSH = "self.pending.push((h, Value::Bits(value as u32 as u64)))"
I64_PUSH = "self.pending.push((h, Value::Bits(value as u64)))"
LOCAL_PUSH = "self.pending.push((h, Value::Slot(local_index as usize)));"

def extract(source: str) -> tuple[str, str, str]:
    for statement in (
        "I32Const { value } => " + I32_PUSH + ",",
        "I64Const { value } => " + I64_PUSH + ",",
        "LocalGet { local_index } if !wide => {\n                " + LOCAL_PUSH,
    ):
        if source.count(statement) != 1:
            raise ValueError("unsupported or ambiguous actual emit append fragment")
    return I32_PUSH, I64_PUSH, LOCAL_PUSH

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", required=True, type=Path)
    parser.add_argument("--source", type=Path, default=HERE.parent / "src/lower/expressions.rs")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    source, out, verus = args.source.resolve(), args.out.resolve(), args.verus.resolve()
    out.mkdir(parents=True, exist_ok=False)
    data = source.read_bytes()
    text = data.decode()
    body = extract_take(text)
    i32_push, i64_push, local_push = extract(text)
    take_template = (HERE / "optimizer_take_template.rs").read_text()
    bridge_template = (HERE / "optimizer_take_bridge.rs.in").read_text()
    emit_template = (HERE / "optimizer_emit_push.rs.in").read_text()
    model = (HERE / "optimizer_pending.rs").read_bytes()
    (out / "optimizer_pending.rs").write_bytes(model)
    take = replace_once(take_template, "@ACTUAL_TAKE_BODY@", body)
    variants = {
        "positive": (i32_push, i64_push, local_push),
        "wrong_i32_sign_ext": (replace_once(i32_push, "value as u32 as u64", "value as u64"), i64_push, local_push),
        "wrong_i64_narrow": (i32_push, replace_once(i64_push, "value as u64", "value as u32 as u64"), local_push),
        "wrong_local_index": (i32_push, i64_push, replace_once(local_push, "local_index as usize", "h")),
    }
    evidence = {"status": "verified_projected_emit_append_fragments",
                "source_pin": source_pin(source, data), "source_sha256": digest(data),
                "take_body_sha256": digest(body.encode()), "pending_model_sha256": digest(model),
                "take_template_sha256": digest(take_template.encode()), "bridge_template_sha256": digest(bridge_template.encode()),
                "emit_template_sha256": digest(emit_template.encode()), "i32_push_sha256": digest(i32_push.encode()),
                "i64_push_sha256": digest(i64_push.encode()), "local_push_sha256": digest(local_push.encode()),
                "verus_version": subprocess.check_output([str(verus), "--version"], text=True).strip(), "minimum_positive_verified": 28,
                "negative_contract": "exact named postcondition and positive verified count minus one",
                "cases": {}}
    positive_verified = None
    for name, (i32, i64, local) in variants.items():
        target = out / (name + ".rs")
        emit = replace_once(replace_once(replace_once(emit_template, "@I32_PUSH@", i32),
                        "@I64_PUSH@", i64), "@LOCAL_PUSH@", local)
        # Preserve each inserted executable tail in its own function.
        if emit.count("        " + i32 + "\n") < 1 or emit.count("        " + i64 + "\n") < 1 or emit.count("        " + local + "\n") != 1:
            raise ValueError("actual append fragments not preserved")
        code = take + "\nmod optimizer_pending;\n" + bridge_template + "\n" + emit
        target.write_text(code)
        case = verify(verus, target, "positive" if name == "positive" else "negative",
                      args.timeout, "ensures final(self).ops == old(self).ops")
        actual_verified = case["verification"]["verified"]
        if name == "positive":
            if actual_verified < 28:
                raise RuntimeError("positive proof count below verified minimum")
            positive_verified = actual_verified
        elif positive_verified is None or actual_verified != positive_verified - 1:
            raise RuntimeError("negative lost more than the single intended obligation")
        evidence["cases"][name] = case
        print(name, case["verification"], flush=True)
    (out / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")

if __name__ == "__main__":
    main()
