#!/usr/bin/env python3
"""Verify the bounded-scope worker temporal model against official TLA modules.

The actual Igata source bytes are pinned for the documented model mapping;
no executable/native implementation refinement is asserted by this runner.
All generated artifacts and upstream dependencies are isolated from Cargo.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
# Both runtime file revisions below are independently reviewed exact
# pins. b4c91aa adds only four fused-memory word helpers, outside the
# mapped worker/tick/cancel code. Worker source bytes are unchanged.
SOURCE_HASHES = {
    "src/worker.in": (
        "8ad0adc62e9f02880500b5bbf9f2d5e7fb1c2751ab0f44ba83fd2fa3c5e1229e",
    ),
    "src/runtime.rs": (
        "157da30968e2d6365d8e365a0604674b7610e52fc042c556833005a8a560a787",
        "0f1aa87d571052dab692ea539517a06426fa7fa2a3988b6dc2908b8a9bf31d40",
    ),
}
RUNTIME_FRAGMENTS = {
    "tick": (
        rb"    pub fn tick\(&mut self, cost: u64\) -> Result<\(\), Trap> \{[\s\S]*?^    \}",
        "3b3897c04cf066c15272cf05a58b91aa0ba76fbfdaed9d6579476ac1cbab56b4",
    ),
    "set_request_cancel": (
        rb"    pub fn set_request_cancel\([\s\S]*?^    \}",
        "594e1362dd5e40a42987c303b3a986cdea4c358d8844cf9c8277ea27d0ba799e",
    ),
}
WRAPPER_MODULES = "\npub mod worker_protocol;\n"
NEGATIVE_MODULE = "mod worker_protocol_negative;\n"
NEGATIVES = (
    "incorrect_cancel_priority",
    "incorrect_cancelled_tick_debits",
    "incorrect_notify_before_publish",
    "incorrect_duplicate_publication",
    "incorrect_consume_before_publish",
    "incorrect_unconditional_notification_progress",
)

def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def source_pin(root: Path) -> dict:
    def git(*args: str) -> bytes:
        return subprocess.check_output(["git", "-C", str(root), *args])
    revision = git("rev-parse", "HEAD").decode().strip()
    hashes = {}
    for path, accepted in SOURCE_HASHES.items():
        data = (root / path).read_bytes()
        actual = digest(data)
        if git("show", f"{revision}:{path}") != data or actual not in accepted:
            raise RuntimeError(f"model mapping source changed: {path}; inspect and revalidate")
        hashes[path] = {"sha256": actual, "bytes": len(data)}
    runtime = (root / "src/runtime.rs").read_bytes()
    fragments = {}
    for name, (pattern, expected) in RUNTIME_FRAGMENTS.items():
        matches = re.findall(pattern, runtime, re.M)
        if len(matches) != 1 or digest(matches[0]) != expected:
            raise RuntimeError(f"mapped runtime fragment changed: {name}")
        fragments[name] = {"sha256": expected, "bytes": len(matches[0])}
    return {"commit": revision, "files": hashes, "mapped_runtime_fragments": fragments}

def verify(verus: Path, source: Path, output: Path, negative: bool, timeout: int) -> dict:
    proc = subprocess.run([str(verus), "--crate-type", "lib", "--num-threads", "1",
                           "--no-cheating", "--multiple-errors", "10", str(source)],
                          cwd=source.parent, timeout=timeout, capture_output=True,
                          text=True, check=False)
    log = proc.stdout + proc.stderr
    output.write_text(log)
    match = re.findall(r"verification results:: (\d+) verified, (\d+) errors", log)
    if len(match) != 1:
        raise RuntimeError("no unique Verus result")
    verified, errors = map(int, match[0])
    diagnostics = [line for line in log.splitlines() if line.startswith("error:")]
    if negative:
        names = re.findall(r"proof fn (incorrect_\w+)\(\)", log)
        if (proc.returncode != 1 or verified != 153 or errors != len(NEGATIVES)
                or diagnostics.count("error: postcondition not satisfied") != len(NEGATIVES)
                or set(names) != set(NEGATIVES)
                or any(not line.startswith(("error: postcondition not satisfied", "error: aborting due to"))
                       for line in diagnostics)):
            raise RuntimeError("negative proof did not reject exactly the intended false properties")
    elif proc.returncode != 0 or (verified, errors) != (153, 0) or diagnostics:
        raise RuntimeError("positive temporal model did not verify all 145 upstream + 8 worker obligations")
    return {"exit": proc.returncode, "verified": verified, "errors": errors,
            "wrapper_sha256": digest(source.read_bytes()), "log_sha256": digest(log.encode()),
            "negative_properties": list(NEGATIVES) if negative else []}

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--upstream-source", type=Path, help="existing official pinned source tree")
    parser.add_argument("--igata-root", type=Path, default=HERE.parent.parent)
    parser.add_argument("--prepare-script", type=Path, default=HERE / "prepare.py")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    verus, out = args.verus.resolve(), args.out.resolve()
    pin = source_pin(args.igata_root.resolve())
    out.mkdir(parents=True, exist_ok=False)
    upstream = out / "upstream"
    prepare = args.prepare_script.resolve(strict=True)
    cmd = ["python3", "-B", str(prepare), "--verus", str(verus), "--output", str(upstream),
           "--timeout", str(args.timeout)]
    if args.upstream_source:
        cmd.extend(["--source", str(args.upstream_source.resolve())])
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False, timeout=args.timeout + 60)
    (out / "prepare.log").write_text(proc.stdout + proc.stderr)
    if proc.returncode != 0:
        raise RuntimeError("official upstream preparation failed")
    upstream_evidence = json.loads((upstream / "upstream_evidence.json").read_text())
    if upstream_evidence["status"] != "verified_upstream_library_only" or upstream_evidence["verified"] != 145:
        raise RuntimeError("unexpected upstream proof receipt")
    src = upstream / "src"
    model = HERE / "worker_protocol.rs"
    negative = HERE / "worker_protocol_negative.rs"
    (src / model.name).write_bytes(model.read_bytes())
    (src / negative.name).write_bytes(negative.read_bytes())
    root = (src / "lib.rs").read_bytes()
    positive_wrapper = src / "igata_worker_positive.rs"
    negative_wrapper = src / "igata_worker_negative.rs"
    positive_wrapper.write_bytes(root + WRAPPER_MODULES.encode())
    negative_wrapper.write_bytes(root + WRAPPER_MODULES.encode() + NEGATIVE_MODULE.encode())
    result = {"status": "verified_abstract_worker_protocol",
              "igata_source_pin": pin, "upstream": upstream_evidence,
              "prepare_sha256": digest(prepare.read_bytes()),
              "worker_model_sha256": digest(model.read_bytes()),
              "negative_sha256": digest(negative.read_bytes()),
              "cases": {}}
    for name, wrapper, is_negative in (("positive", positive_wrapper, False),
                                      ("negative", negative_wrapper, True)):
        result["cases"][name] = verify(verus, wrapper, out / (name + ".log"), is_negative, args.timeout)
        print(name, result["cases"][name], flush=True)
    for path, evidence in upstream_evidence["sources"].items():
        if digest((upstream / path).read_bytes()) != evidence["sha256"]:
            raise RuntimeError(f"pinned upstream source changed after worker proof: {path}")
    (out / "worker_evidence.json").write_text(json.dumps(result, indent=2) + "\n")

if __name__ == "__main__":
    main()
