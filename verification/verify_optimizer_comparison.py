#!/usr/bin/env python3
"""Verify exact comparison selector fragments from the ordinary optimizer."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_optimizer_selector import digest, replace_once, source_pin, verify

DECODE = "        let op = tag - if tag < 0x51 { 0x46 } else { 0x51 };"
SAME = "matches!(op, 0 | 6..=9)"
MIRROR = "[0, 1, 4, 5, 2, 3, 8, 9, 6, 7][op as usize]"

def extract(source: str) -> tuple[str, str, str]:
    start = source.index("fn reduce(tag: u8, lhs: &Value, rhs: &Value)")
    stop = source.index("fn safe_divisor(tag: u8, n: u64)", start)
    region = source[start:stop]
    for fragment in (DECODE, SAME, MIRROR):
        if region.count(fragment) != 1:
            raise ValueError("unsupported or ambiguous comparison selector fragment")
    return DECODE, SAME, MIRROR

def overlay(template: str, decode: str, same: str, mirror: str) -> str:
    if template.count("@DECODE@") != 2:
        raise ValueError("two exact decode occurrences expected")
    code = template.replace("@DECODE@", decode)
    code = replace_once(replace_once(code, "@SAME_CONSTANT@", same), "@MIRROR_TABLE@", mirror)
    if code.count(decode) != 2 or code.count(same) != 1 or code.count(mirror) != 1:
        raise ValueError("exact executable fragments not preserved")
    return code

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", required=True, type=Path)
    parser.add_argument("--source", type=Path, default=HERE.parent / "src/lower/expressions.rs")
    parser.add_argument("--semantics", type=Path, default=HERE / "wasm_semantics.rs")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    source, semantics, out = args.source.resolve(), args.semantics.resolve(), args.out.resolve()
    verus = args.verus.resolve()
    out.mkdir(parents=True, exist_ok=False)
    source_bytes, semantics_bytes = source.read_bytes(), semantics.read_bytes()
    decode, same, mirror = extract(source_bytes.decode())
    (out / "wasm_semantics.rs").write_bytes(semantics_bytes)
    template = (HERE / "optimizer_comparison_template.rs").read_text()
    variants = {
        "positive": (same, mirror, ""),
        "wrong_same_eq": (replace_once(same, "0 | 6..=9", "1 | 6..=9"), mirror,
            "ensures source_comparison(tag, raw, raw) == Some(w::bool_i32(result)),"),
        "wrong_mirror_signed": (same, replace_once(mirror, "4, 5, 2, 3", "2, 5, 4, 3"),
            "ensures tag_from_offset(tag, result) == mirrored_comparison_tag(tag),"),
        "wrong_mirror_unsigned": (same, replace_once(mirror, "4, 5, 2, 3", "4, 3, 2, 5"),
            "ensures tag_from_offset(tag, result) == mirrored_comparison_tag(tag),"),
    }
    evidence = {"source_pin": source_pin(source, source_bytes),
                "source_sha256": digest(source_bytes),
                "decode_sha256": digest(decode.encode()), "same_sha256": digest(same.encode()),
                "mirror_table_sha256": digest(mirror.encode()),
                "semantics_pin": source_pin(semantics, semantics_bytes),
                "semantics_sha256": digest(semantics_bytes), "template_sha256": digest(template.encode()),
                "verus_version": subprocess.check_output([str(verus), "--version"], text=True).strip(),
                "cases": {}}
    for name, (case_same, case_mirror, postcondition) in variants.items():
        target = out / (name + ".rs")
        target.write_text(overlay(template, decode, case_same, case_mirror))
        evidence["cases"][name] = verify(verus, target, "positive" if name == "positive" else "negative",
                                          args.timeout, postcondition)
        print(name, evidence["cases"][name]["verification"], flush=True)
    (out / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")

if __name__ == "__main__":
    main()
