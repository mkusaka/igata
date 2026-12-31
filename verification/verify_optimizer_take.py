#!/usr/bin/env python3
"""Verify the exact Expressions::take body in a projected token/Vec model."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_optimizer_selector import digest, replace_once, source_pin, verify

SIGNATURE = "    fn take(&mut self, slot: usize) -> Value "
EXPECTED_VALUE_ENUM = """enum Value {
    Slot(usize),
    Word(usize),
    Bits(u64),
    Term(String),
    Choice(String),
    WordChoice(String),
}"""
EXPECTED_STATE = """pub(super) struct Expressions {
    pending: Vec<(usize, Value)>,
    ops: usize,
}"""

def extract(source: str) -> str:
    if source.count(EXPECTED_VALUE_ENUM) != 1 or source.count(EXPECTED_STATE) != 1:
        raise ValueError("unexpected projected Value/Expressions shape")
    matches = re.findall(r"(?m)^" + re.escape(SIGNATURE) + r"(\{[\s\S]*?^    \})", source)
    if len(matches) != 1:
        raise ValueError("actual take body not found unambiguously")
    body = matches[0]
    if body.count("{") != body.count("}") or '"' in body or "//" in body:
        raise ValueError("unsupported take body")
    return body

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
    template = (HERE / "optimizer_take_template.rs").read_text()
    variants = {
        "positive": body,
        "wrong_fallback": replace_once(body, "Value::Slot(slot)", "Value::Slot(0)"),
        "wrong_pending_value": replace_once(body, "            value\n", "            Value::Slot(i)\n"),
        "wrong_no_pop": replace_once(body, "self.pending.pop()", "None::<(usize, Value)>"),
    }
    evidence = {"status": "verified_projected_take_fragment",
                "source_pin": source_pin(source, data), "source_sha256": digest(data),
                "take_body_sha256": digest(body.encode()), "template_sha256": digest(template.encode()),
                "verus_version": subprocess.check_output([str(verus), "--version"], text=True).strip(),
                "cases": {}}
    for name, variant in variants.items():
        target = out / (name + ".rs")
        code = replace_once(template, "@ACTUAL_TAKE_BODY@", variant)
        if code.count(variant) != 1:
            raise ValueError("take body not exactly preserved")
        target.write_text(code)
        evidence["cases"][name] = verify(verus, target, "positive" if name == "positive" else "negative",
                                          args.timeout, "ensures final(self).ops == old(self).ops")
        print(name, evidence["cases"][name]["verification"], flush=True)
    (out / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")

if __name__ == "__main__":
    main()
