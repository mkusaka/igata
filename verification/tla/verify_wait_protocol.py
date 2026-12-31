#!/usr/bin/env python3
"""Verify the distinguished-waiter model using exact upstream TLA sources.

Mapped executable source and historical Loom receipt are checked for identity,
not claimed as a proof of native synchronization/refinement. No ordinary Cargo
dependency or executable/source mutation is introduced.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent
SOURCE_HASHES = {
    "src/threads.rs": ("99f6f2b07d192dcbf51263a7563ce438908009b570381f80c03357466867ba0e",),
    # The second runtime revision adds fused-memory primitives outside tick.
    "src/runtime.rs": (
        "157da30968e2d6365d8e365a0604674b7610e52fc042c556833005a8a560a787",
        "0f1aa87d571052dab692ea539517a06426fa7fa2a3988b6dc2908b8a9bf31d40",
    ),
}
FRAGMENTS = {
    "shared_notify": ("src/threads.rs", rb"^    (fn notify\([\s\S]*?^    \})",
                      "b564f177a0efe93a6d196f0f937bd811635ed1473f10efa4b906c1ce2647db1a"),
    "atomic_notify": ("src/threads.rs", rb"^    (pub fn atomic_notify\([\s\S]*?^    \})",
                      "03bbeae231ae39f7ac988a918042fefe0bc55fdec47cfacd3cf0f6881e760914"),
    "atomic_wait": ("src/threads.rs", rb"^    (pub fn atomic_wait\([\s\S]*?^    \})",
                    "cfe83c926a3aa52d95fb17e661d69bde8af7f5b552b908e7ec14ea6282b51d3b"),
    "runtime_tick": ("src/runtime.rs", rb"    pub fn tick\(&mut self, cost: u64\) -> Result<\(\), Trap> \{[\s\S]*?^    \}",
                     "3b3897c04cf066c15272cf05a58b91aa0ba76fbfdaed9d6579476ac1cbab56b4"),
}
UPSTREAM_VERIFIED = 145
MODEL_VERIFIED = 18
NEGATIVES = {
    "negative": (
        "incorrect_notify_uses_full_u64_count",
        "incorrect_notify_skips_fifo_prefix",
        "incorrect_foreign_address_notifies",
        "incorrect_notify_before_registration_is_remembered",
        "incorrect_zero_timeout_beats_mismatch",
        "incorrect_mismatch_beats_entry_cancel",
        "incorrect_ready_beats_cancel",
        "incorrect_timeout_beats_ready",
        "incorrect_infinite_timeout_finishes_on_elapsed",
        "incorrect_finite_timeout_leaves_stale_registration",
    ),
    "temporal_negative": (
        "incorrect_unfair_notification_guarantees_progress",
        "incorrect_cancelled_ready_waiter_removes_another_waiter",
        "incorrect_cancelled_unnotified_waiter_leaks_registration",
    ),
}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def source_pin(root: Path) -> dict:
    def git(*args: str) -> bytes:
        return subprocess.check_output(["git", "-C", str(root), *args])
    revision = git("rev-parse", "HEAD").decode().strip()
    files = {}
    contents = {}
    for path, accepted in SOURCE_HASHES.items():
        data = (root / path).read_bytes()
        actual = digest(data)
        if git("show", f"{revision}:{path}") != data or actual not in accepted:
            raise RuntimeError(f"mapped source changed: {path}; inspect and revalidate")
        files[path] = {"sha256": actual, "bytes": len(data)}
        contents[path] = data
    fragments = {}
    for name, (path, pattern, expected) in FRAGMENTS.items():
        matches = re.findall(pattern, contents[path], re.M)
        if len(matches) != 1 or digest(matches[0]) != expected:
            raise RuntimeError(f"mapped method changed: {name}")
        fragments[name] = {"path": path, "sha256": expected, "bytes": len(matches[0])}
    # This is a source-identity cross-check to an independent prior Loom
    # exact-method result, not a rerun and not a native proof substitution.
    loom_path = "verification/loom/evidence.json"
    loom_bytes = (root / loom_path).read_bytes()
    if git("show", f"{revision}:{loom_path}") != loom_bytes:
        raise RuntimeError("Loom receipt bytes differ from committed source")
    loom = json.loads(loom_bytes)
    if (loom["actual_threads_source_sha256"] != files["src/threads.rs"]["sha256"]
            or loom["actual_notify_method_sha256"] != fragments["shared_notify"]["sha256"]
            or loom["positive_method_exact_extraction"] is not True
            or loom["results"]["registered_waiter_not_lost"] != "PASS"
            or loom["results"]["notification_selects_count_and_address"] != "PASS"
            or loom["results"]["cargo_test_exit"] != 0):
        raise RuntimeError("Loom historical receipt does not match the same notify method and expected bounded result")
    return {"commit": revision, "files": files, "mapped_fragments": fragments,
            "historical_loom_receipt": {"path": loom_path, "sha256": digest(loom_bytes),
                "source_revision": loom["source_revision"], "bounds": loom["bounds"],
                "scope": loom["scope"], "rerun": False}}


def verify(verus: Path, source: Path, log_path: Path, expected: tuple[str, ...], timeout: int) -> dict:
    command = [str(verus), "--crate-type", "lib", "--num-threads", "1", "--no-cheating",
               "--multiple-errors", "10", str(source)]
    proc = subprocess.run(command, cwd=source.parent, timeout=timeout, capture_output=True,
                          text=True, check=False)
    log = proc.stdout + proc.stderr
    log_path.write_text(log)
    results = re.findall(r"verification results:: (\d+) verified, (\d+) errors", log)
    if len(results) != 1:
        raise RuntimeError("no unique Verus result")
    verified, errors = map(int, results[0])
    diagnostics = [line for line in log.splitlines() if line.startswith("error:")]
    if expected:
        names = re.findall(r"proof fn (incorrect_\w+)\(\)", log)
        if (proc.returncode != 1 or verified != UPSTREAM_VERIFIED + MODEL_VERIFIED
                or errors != len(expected) or len(names) != len(expected) or set(names) != set(expected)
                or diagnostics.count("error: postcondition not satisfied") != len(expected)
                or any(not line.startswith(("error: postcondition not satisfied", "error: aborting due to"))
                       for line in diagnostics)):
            raise RuntimeError("negative proof did not reject exactly the intended false properties")
    elif proc.returncode != 0 or (verified, errors) != (UPSTREAM_VERIFIED + MODEL_VERIFIED, 0) or diagnostics:
        raise RuntimeError("positive wait protocol did not verify the full upstream and Igata obligations")
    return {"exit": proc.returncode, "verified": verified, "errors": errors,
            "wrapper_sha256": digest(source.read_bytes()), "log_sha256": digest(log.encode()),
            "intended_rejections": list(expected)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--upstream-source", type=Path)
    parser.add_argument("--igata-root", type=Path, default=HERE.parent.parent)
    parser.add_argument("--prepare-script", type=Path, default=HERE / "prepare.py")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    verus, out = args.verus.resolve(strict=True), args.out.resolve()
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
    if (upstream_evidence["status"] != "verified_upstream_library_only"
            or upstream_evidence["verified"] != UPSTREAM_VERIFIED or upstream_evidence["errors"] != 0):
        raise RuntimeError("unexpected upstream-only proof receipt")
    src = upstream / "src"
    names = {"positive": "wait_protocol.rs", "negative": "wait_protocol_negative.rs",
             "temporal_negative": "wait_protocol_temporal_negative.rs"}
    for filename in names.values():
        (src / filename).write_bytes((HERE / filename).read_bytes())
    root = (src / "lib.rs").read_bytes() + b"\npub mod wait_protocol;\n"
    result = {"status": "verified_abstract_wait_protocol", "igata_source_pin": pin,
              "upstream": upstream_evidence, "prepare_sha256": digest(prepare.read_bytes()),
              "wait_model_sha256": digest((HERE / names["positive"]).read_bytes()),
              "negative_sha256": {case: digest((HERE / names[case]).read_bytes()) for case in NEGATIVES},
              "upstream_verified": UPSTREAM_VERIFIED, "igata_model_verified": MODEL_VERIFIED,
              "scope": "distinguished waiter projection for one resolved address; FIFO rank and sampled transition safety; conditional ready-to-return liveness; native synchronization, callsite, actual runtime scheduling and deadline/clock/relaxed observation refinement unproved",
              "cases": {}}
    for case, filename in names.items():
        wrapper = src / f"igata_wait_{case}.rs"
        extra = b"" if case == "positive" else f"mod {Path(filename).stem};\n".encode()
        wrapper.write_bytes(root + extra)
        evidence = verify(verus, wrapper, out / (case + ".log"), NEGATIVES.get(case, ()), args.timeout)
        result["cases"][case] = evidence
        print(case, evidence, flush=True)
    for path, evidence in upstream_evidence["sources"].items():
        if digest((upstream / path).read_bytes()) != evidence["sha256"]:
            raise RuntimeError(f"pinned upstream source changed: {path}")
    (out / "wait_protocol_evidence.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
