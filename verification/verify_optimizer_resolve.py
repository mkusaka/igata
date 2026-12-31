#!/usr/bin/env python3
"""Verify exact Reduction::resolve over a token/slot/read-set projection."""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_optimizer_selector import digest, replace_once, source_pin

SOURCE_SHA = "d2b1a1e8f604e897869f0439ea2532ba0b2c8d016ff47567d7a1af1cb11288f4"
BODY_SHA = "2c70f09a12f5ce806523c52a67392705add8b156cae50a4bc610146f4440cbb7"
SIGNATURE = "    fn resolve(self, lhs: Value, rhs: Value) -> Value "
VALUE = """enum Value {
    Slot(usize),
    Word(usize),
    Bits(u64),
    Term(String),
    Choice(String),
    WordChoice(String),
}"""
REDUCTION = """enum Reduction {
    Constant(u64),
    Pass { right: bool, word: bool },
}"""
MUTATIONS = {
    "wrong_side": ("if right { rhs } else { lhs }", "if right { lhs } else { rhs }"),
    "slot_loses_word": ("Value::Slot(i) if word => Value::Word(i)", "Value::Slot(i) if word => Value::Slot(i)"),
    "choice_loses_word": ("Value::Choice(text) if word => Value::WordChoice(text)", "Value::Choice(text) if word => Value::Choice(text)"),
    "bits_loses_word": ("Value::Bits(n) if word => Value::Bits(n as u32 as u64)", "Value::Bits(n) if word => Value::Bits(n)"),
    "constant_corrupted": ("Self::Constant(n) => Value::Bits(n)", "Self::Constant(n) => Value::Bits(n.wrapping_add(1))"),
    "i64_slot_truncated": ("Value::Slot(i) if word => Value::Word(i)", "Value::Slot(i) => Value::Word(i)"),
}
EVAL = "value_eval(out,slots,token)==resolve_eval(self,lhs,rhs,slots,token)"
READS = "value_reads(out,reads)==resolve_reads(self,lhs,rhs,reads)"

def extract(data: bytes) -> str:
    if digest(data) != SOURCE_SHA:
        raise ValueError("source changed; exact re-admission required")
    source = data.decode()
    if source.count(VALUE) != 1 or source.count(REDUCTION) != 1:
        raise ValueError("actual projected Value/Reduction shape changed")
    bodies = re.findall(r"(?m)^" + re.escape(SIGNATURE) + r"(\{[\s\S]*?^    \})", source)
    if len(bodies) != 1 or digest(bodies[0].encode()) != BODY_SHA:
        raise ValueError("actual resolve body changed or ambiguous")
    return bodies[0]

def verify(verus: Path, target: Path, name: str, timeout: int) -> dict:
    command = [str(verus), "--crate-type", "lib", "--num-threads", "1",
               "--no-cheating", "--multiple-errors", "10", str(target)]
    run = subprocess.run(command, cwd=target.parent, capture_output=True, text=True,
                         timeout=timeout, check=False)
    log = run.stdout + run.stderr
    target.with_suffix(".log").write_text(log)
    result = re.findall(r"verification results:: (\d+) verified, (\d+) errors", log)
    if len(result) != 1:
        raise ValueError(f"missing/ambiguous verifier result: {name}")
    counts = list(map(int, result[0]))
    diagnostics = [l for l in log.splitlines() if l.startswith("error:")]
    expected = [] if name == "positive" else [EVAL, READS] if name == "wrong_side" else [EVAL]
    if name == "positive":
        if run.returncode != 0 or counts != [3, 0] or diagnostics:
            raise ValueError("positive failed")
    else:
        specific = re.findall(r"error: postcondition not satisfied\n(.*?failed this postcondition)",
                              log, re.S)
        unexpected = [l for l in diagnostics if not (l == "error: postcondition not satisfied"
                         or l.startswith("error: aborting due to"))]
        matched = [[target for target in (EVAL, READS) if target in d] for d in specific]
        if (run.returncode != 1 or counts != [2, 1] or unexpected
            or diagnostics.count("error: postcondition not satisfied") != len(expected)
            or matched != [[target] for target in expected]):
            raise ValueError(f"incorrect or unrelated rejection: {name}")
    return {"verification": {"verified": counts[0], "errors": counts[1], "exit": run.returncode},
            "generated_sha256": digest(target.read_bytes()), "log_sha256": digest(log.encode()),
            "expected_postconditions": expected, "intended_rejections": len(expected),
            "other_errors": 0, "command_options": command[1:-1]}

def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--verus", required=True, type=Path)
    p.add_argument("--source", type=Path, default=HERE.parent / "src/lower/expressions.rs")
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--timeout", type=int, default=120)
    a = p.parse_args()
    source, out, verus = a.source.resolve(), a.out.resolve(), a.verus.resolve()
    data = source.read_bytes()
    body = extract(data)
    template = (HERE / "optimizer_resolve_template.rs").read_text()
    evidence = {"status": "verified_actual_resolve_projected_values_and_read_dependencies",
                "source_pin": source_pin(source, data), "source_sha256": digest(data),
                "body_sha256": digest(body.encode()), "template_sha256": digest(template.encode()),
                "verus_version": subprocess.check_output([str(verus), "--version"], text=True).strip(),
                "cases": {}}
    out.mkdir(parents=True, exist_ok=False)
    for name, variant in {"positive": body, **{
        n: replace_once(body, old, new) for n, (old, new) in MUTATIONS.items()
    }}.items():
        code = replace_once(template, "@BODY@", variant)
        if code.count(variant) != 1:
            raise ValueError("executable body not exactly preserved")
        target = out / f"resolve_{name}.rs"
        target.write_text(code)
        evidence["cases"][name] = verify(verus, target, name, a.timeout)
        evidence["cases"][name]["body_sha256"] = digest(variant.encode())
        print(name, evidence["cases"][name]["verification"],
              "exact diagnostics", evidence["cases"][name]["intended_rejections"], flush=True)
    evidence["positive_verified"] = 3
    evidence["negative_cases"] = 6
    evidence["intended_negative_postconditions"] = 7
    evidence["ordinary_cargo_or_runtime_changes"] = False
    (out / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")

if __name__ == "__main__":
    main()
