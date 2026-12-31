#!/usr/bin/env python3
"""Verify the exact projected take plus abstract pending-state bridge."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_optimizer_selector import digest, replace_once, source_pin, verify
from verify_optimizer_take import extract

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
    body = extract(data.decode())
    take_template = (HERE / "optimizer_take_template.rs").read_text()
    bridge_template = (HERE / "optimizer_take_bridge.rs.in").read_text()
    model = (HERE / "optimizer_pending.rs").read_bytes()
    (out / "optimizer_pending.rs").write_bytes(model)
    variants = {
        "positive": body,
        "wrong_fallback": replace_once(body, "Value::Slot(slot)", "Value::Slot(0)"),
        "wrong_pending_value": replace_once(body, "            value\n", "            Value::Slot(i)\n"),
        "wrong_no_pop": replace_once(body, "self.pending.pop()", "None::<(usize, Value)>"),
    }
    evidence = {"status": "verified_projected_take_pending_bridge",
                "source_pin": source_pin(source, data), "source_sha256": digest(data),
                "take_body_sha256": digest(body.encode()), "take_template_sha256": digest(take_template.encode()),
                "pending_model_sha256": digest(model), "bridge_template_sha256": digest(bridge_template.encode()),
                "verus_version": subprocess.check_output([str(verus), "--version"], text=True).strip(),
                "minimum_positive_verified": 19,
                "negative_contract": "exact named postcondition and positive verified count minus one",
                "cases": {}}
    positive_verified = None
    for name, variant in variants.items():
        target = out / (name + ".rs")
        take = replace_once(take_template, "@ACTUAL_TAKE_BODY@", variant)
        code = take + "\nmod optimizer_pending;\n" + bridge_template
        if code.count(variant) != 1:
            raise ValueError("actual take body not preserved exactly")
        target.write_text(code)
        case = verify(verus, target, "positive" if name == "positive" else "negative",
                      args.timeout, "ensures final(self).ops == old(self).ops")
        actual_verified = case["verification"]["verified"]
        if name == "positive":
            if actual_verified < 19:
                raise RuntimeError("positive proof count below verified minimum")
            positive_verified = actual_verified
        elif positive_verified is None or actual_verified != positive_verified - 1:
            raise RuntimeError("negative lost more than the single intended obligation")
        evidence["cases"][name] = case
        print(name, case["verification"], flush=True)
    (out / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")

if __name__ == "__main__":
    main()
