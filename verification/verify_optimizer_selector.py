#!/usr/bin/env python3
"""Prove the actual literal-divisor guard.

No normal compiler code is altered. The source fragments must be extracted
unambiguously, and every executable body is preserved byte-for-byte apart
from explicitly named negative controls. No host/runtime or deferred-slot
lifetime proof is implied.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
SIGNATURE = "fn safe_divisor(tag: u8, n: u64) -> bool "
PREFIX = "\n    proof { w::lemma_raw_slot_i32(n); }"

def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def replace_once(text: str, old: str, new: str) -> str:
    if text.count(old) != 1:
        raise ValueError(f"expected one occurrence of {old!r}")
    return text.replace(old, new, 1)

def extract(source: str) -> str:
    pat = re.compile(r"(?m)^" + re.escape(SIGNATURE) + r"(\{[\s\S]*?^\})")
    matches = list(pat.finditer(source))
    if len(matches) != 1:
        raise ValueError("literal-divisor function not found unambiguously")
    body = matches[0].group(1)
    if body.count("{") != body.count("}") or '"' in body or "//" in body or "/*" in body:
        raise ValueError("unsupported literal-divisor source shape")
    return body

def overlay(template: str, body: str) -> str:
    annotated = "{" + PREFIX + body[1:]
    if "{" + annotated[1 + len(PREFIX):] != body:
        raise ValueError("erasing proof prefix fails to recover exact body")
    return replace_once(template, "@SAFE_DIVISOR_BODY@", annotated)

def source_pin(source: Path, data: bytes) -> dict:
    def git(*args: str) -> bytes:
        return subprocess.run(["git", "-C", str(source.parent), *args], capture_output=True,
                              check=True).stdout
    root = Path(git("rev-parse", "--show-toplevel").decode().strip())
    relative = source.relative_to(root).as_posix()
    commit = git("rev-parse", "HEAD").decode().strip()
    if git("show", f"{commit}:{relative}") != data:
        raise ValueError("source bytes do not match the pinned git commit")
    return {"commit": commit, "path": relative}

def verify(verus: Path, target: Path, expected: str, timeout: int,
           postcondition: str = "ensures result == literal_divisor_expected(tag, n),") -> dict:
    command = [str(verus), "--crate-type", "lib", "--num-threads", "1",
               "--no-cheating", "--multiple-errors", "10", str(target)]
    run = subprocess.run(command, cwd=target.parent, capture_output=True,
                         text=True, timeout=timeout, check=False)
    log = run.stdout + run.stderr
    target.with_suffix(".log").write_text(log)
    result = re.findall(r"verification results:: (\d+) verified, (\d+) errors", log)
    if len(result) != 1:
        raise ValueError(f"no unique verifier result for {target.name}")
    verified, errors = map(int, result[0])
    diagnostics = [line for line in log.splitlines() if line.startswith("error:")]
    if expected == "positive":
        if run.returncode != 0 or errors != 0 or not verified or diagnostics:
            raise ValueError(f"positive proof failed: {target.name}")
    else:
        unexpected = [line for line in diagnostics if not (
            line.startswith("error: postcondition not satisfied")
            or line.startswith("error: aborting due to")
        )]
        if (run.returncode != 1 or errors != 1 or unexpected
                or diagnostics.count("error: postcondition not satisfied") != 1
                or postcondition not in log):
            raise ValueError(f"negative was not rejected by exactly one intended postcondition: {target.name}")
    return {"verification": {"verified": verified, "errors": errors, "exit": run.returncode},
            "sha256": digest(target.read_bytes()), "log_sha256": digest(log.encode()),
            "expected": expected}

def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--verus", required=True, type=Path)
    parser.add_argument("--source", type=Path, default=HERE.parent / "src/lower/expressions.rs")
    parser.add_argument("--semantics", type=Path, default=HERE / "wasm_semantics.rs")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    source, semantics, out = args.source.resolve(), args.semantics.resolve(), args.out.resolve()
    verus = args.verus.resolve()
    out.mkdir(parents=True, exist_ok=False)
    source_bytes = source.read_bytes()
    body = extract(source_bytes.decode())
    semantics_bytes = semantics.read_bytes()
    (out / "wasm_semantics.rs").write_bytes(semantics_bytes)
    template = (HERE / "optimizer_selector_template.rs").read_text()
    cases = {
        "positive": body,
        "wrong_i32_zero": replace_once(body, "n as u32 != 0", "true"),
        "wrong_i32_high_bits_only": replace_once(body, "n as u32 != 0", "n != 0"),
        "wrong_i64_zero": replace_once(body, "n != 0", "true"),
        "wrong_i32_signed_min": replace_once(body, " && !(tag == 0x6d && n as u32 == u32::MAX)", ""),
        "wrong_i64_signed_min": replace_once(body, " && !(tag == 0x7f && n == u64::MAX)", ""),
    }
    evidence = {
        "source_pin": source_pin(source, source_bytes),
        "source_sha256": digest(source_bytes),
        "safe_divisor_body_sha256": digest(body.encode()),
        "semantics_pin": source_pin(semantics, semantics_bytes),
        "semantics_sha256": digest(semantics_bytes),
        "template_sha256": digest(template.encode()),
        "verus_version": subprocess.run([str(verus), "--version"], capture_output=True,
                                       text=True, check=True).stdout.strip(),
        "cases": {},
    }
    for name, case_body in cases.items():
        target = out / (name + ".rs")
        target.write_text(overlay(template, case_body))
        evidence["cases"][name] = verify(verus, target, "positive" if name == "positive" else "negative", args.timeout)
        print(name, evidence["cases"][name]["verification"], flush=True)
    (out / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")

if __name__ == "__main__":
    main()
