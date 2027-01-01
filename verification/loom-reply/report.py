#!/usr/bin/env python3
"""Fail closed on the two independent Loom Reply group receipts. No raw logs."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re

H = re.compile(r"[0-9a-f]{64}")
OID = re.compile(r"[0-9a-f]{40}(?:[0-9a-f]{24})?")
PINS = {
    "src/worker.in": "8ad0adc62e9f02880500b5bbf9f2d5e7fb1c2751ab0f44ba83fd2fa3c5e1229e",
    "verification/loom-reply/build.rs": "099070f10fe45ab6f49ca8458b7766c7547a47988f82b8f2a881e56019e9f9ef",
    "verification/loom-reply/Cargo.toml": "8eea80004da20becf3cd530acbd8f1fcbeea1028ce1559c03fb611c0e386d708",
    "verification/loom-reply/Cargo.lock": "0feba95d16f4b0117b70e292894108145bd1fae6873db194ad3bacb3e4e1a79d",
    "verification/loom-reply/tests/reply.rs": "91a23a638342331e265ba8375d4dc6043c778de22b1cc1d7aaafdbc7e603e663",
}
GEN = "0e0ff1c48a9bcc5668ae79801befe73dcbc9cbdeb8a484e049963befa6364e4b"
BOUNDS = {"max_threads": 3, "max_branches": 1000, "max_permutations": None,
          "preemption_bound": None, "max_duration": None, "checkpoint_file": None,
          "expect_explicit_explore": False}
POS = {"pa::": ["pa::complete_first", "pa::race"],
       "pb::": ["pb::register_first", "pb::replacement"]}
NEG = {
    "negative::lost_wake": ("tests/reply.rs:242:13", "REPLY_MUTANT_LOST_WAKE", "0", "1"),
    "negative::wrong_value": ("tests/reply.rs:254:13", "REPLY_MUTANT_WRONG_VALUE",
                              "Ready(Ok([999]))", "Ready(Ok([42]))"),
    "negative::stale_waker": ("tests/reply.rs:271:13", "REPLY_MUTANT_STALE_WAKER", "0", "1"),
}

def check(ok, reason):
    if not ok:
        raise ValueError(reason)

def decode(data):
    def unique(pairs):
        obj = {}
        for key, value in pairs:
            check(key not in obj, "duplicate JSON key")
            obj[key] = value
        return obj
    def reject_constant(_):
        raise ValueError("nonfinite value")
    return json.loads(data, object_pairs_hook=unique, parse_constant=reject_constant)

def canonical(value):
    return json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":"), allow_nan=False)

def fingerprint(value):
    return sha256(canonical(value).encode("ascii")).hexdigest()

def equal(a, b):
    # In particular, 0 is not false and 1 is not true.
    return canonical(a) == canonical(b)

def hexhash(v):
    return isinstance(v, str) and H.fullmatch(v) is not None

def duration(v, cap):
    return type(v) in (int, float) and 0 <= v <= cap

def positive_bytes(v):
    return type(v) is int and 0 < v <= 262144

def complete_output(row, size_cap):
    return (row["timed_out"] is False and row["output_complete"] is True
            and row["process_reaped"] is True and row["group_gone"] is True
            and row["capture_reason"] is None and row["output_prefix_sha256"] is None
            and equal(row["output_observed_at_least"], row["output_bytes"]) and positive_bytes(row["output_bytes"])
            and row["output_bytes"] <= size_cap and hexhash(row["output_sha256"]))

def tight_read(path, limit):
    p = Path(path)
    check(p.is_file() and not p.is_symlink() and 0 < p.stat().st_size <= limit, "missing or oversized file")
    with p.open("rb") as f:
        data = f.read(limit + 1)
    check(len(data) <= limit, "file grew beyond cap")
    return data

def make_summary(group, data, head, tree, setup, runner):
    check(OID.fullmatch(head) and OID.fullmatch(tree) and hexhash(setup) and hexhash(runner), "invalid identity")
    r = decode(data)
    check(r["schema"] == "igata-loom-reply-group-v3" and r["group"] == group
          and r["status"] == "validated_group_only" and r["stage"] == "complete"
          and equal(r["global_credit"], 0) and equal(r["bounds"], BOUNDS)
          and duration(r["elapsed_from_job_start_seconds"], 1020) and r["elapsed_from_job_start_seconds"] < 1020, "invalid group status")
    check(equal(r["child_timeout_seconds"], 240) and equal(r["live_limit_seconds"], 1020)
          and equal(r["report_reserve_seconds"], 60) and equal(r["capture_limit_bytes"], 262144)
          and equal(r["cleanup_timeout_seconds"], 2) and equal(r["postflight_report_seconds"], 15)
          and equal(r["probe_timeout_seconds"], 6) and equal(r["heartbeat_max_age_seconds"], 5)
          and equal(r["source_guard_seconds"], 3) and equal(r["tool_hash_seconds"], 8)
          and equal(r["generated_guard_seconds"], 2) and equal(r["child_validation_seconds"], 5)
          and equal(r["child_execution_cutoff_seconds"], 238) and equal(r["probe_execution_cutoff_seconds"], 4), "invalid limits")
    expected_sources = {**PINS, "runner": runner}
    check(equal(r["source_before"], expected_sources) and equal(r["source_after"], expected_sources)
          and r["generated_sha256"] == GEN, "wrong source identity")
    tools = r["tools_before"]
    check(isinstance(tools, dict) and set(tools) == {"rustc_version", "rustc_host", "rustc_commit",
          "cargo_version", "cargo_host", "cargo_commit", "mold_version", "rustc_sha256",
          "cargo_sha256", "rustup_sha256", "mold_sha256", "ld_mold_sha256"}
          and equal(tools, r["tools_after"]), "tool mismatch")
    check(tools["rustc_version"] == tools["cargo_version"] == "1.101.0"
          and tools["rustc_host"] == tools["cargo_host"] == "x86_64-unknown-linux-gnu"
          and OID.fullmatch(tools["rustc_commit"]) and OID.fullmatch(tools["cargo_commit"])
          and tools["mold_version"] == "3.1.0"
          and tools["mold_sha256"] == "552ce17739dc46c89f092a37b61bd38caa98305d80b3abdd8a0fde6aef58b5cc"
          and tools["ld_mold_sha256"] == tools["mold_sha256"]
          and all(hexhash(tools[k]) for k in ("rustup_sha256", "rustc_sha256", "cargo_sha256")),
          "unqualified tool identity")
    probs = r["tool_probes_before"]
    after = r["tool_probes_after"]
    check([p["stage"] for p in probs] == [p["stage"] for p in after] ==
          ["resolve_rustc", "resolve_cargo", "rustc_version", "cargo_version", "mold_version"],
          "tool observations not repeatable")
    for before_probe, after_probe in zip(probs, after):
        for p in (before_probe, after_probe):
            check(equal(p["exit"], 0) and duration(p["elapsed_seconds"], 6) and complete_output(p, 65536), "unqualified tool observation")
        check(before_probe["output_sha256"] == after_probe["output_sha256"]
              and before_probe["output_bytes"] == after_probe["output_bytes"], "tool observation changed")
    stable_probes = [[p["stage"], p["output_bytes"], p["output_sha256"]] for p in probs]
    expected = POS if group == "positive" else NEG
    children = r["children"]
    check([c["selector"] for c in children] == list(expected), "unexpected selector inventory")
    for c in children:
        sel = c["selector"]
        check(c["status"] == "validated" and c["stage"] == "complete"
              and c["generated_sha256"] == GEN and duration(c["elapsed_seconds"], 240) and complete_output(c, 262144),
              "incomplete child")
        if group == "positive":
            target = {"tests": POS[sel], "passed": 2, "failed": 0, "ignored": 0, "filtered": 5}
            exit_code = 0
        else:
            src, tag, left, right = NEG[sel]
            target = {"tests": [sel], "passed": 0, "failed": 1, "ignored": 0, "filtered": 6,
                      "rejection": {"source": src, "marker": tag, "left": left, "right": right, "panics": 1}}
            exit_code = 101
        check(equal(c["cargo_exit"], exit_code) and equal(c["parsed"], target), "wrong child outcome")
    return {"schema": "reply-group-summary-v1", "group": group,
            "head": head, "tree": tree, "setup": setup, "runner": runner,
            "source": fingerprint(expected_sources), "tools": fingerprint(tools),
            "observations": fingerprint(stable_probes), "bounds": fingerprint(BOUNDS), "generated": GEN,
            "receipt": sha256(data).hexdigest(), "positives": 4 if group == "positive" else 0,
            "intended_rejections": 0 if group == "positive" else 3}

def aggregate(head, tree, runner, pos, neg):
    skeleton = {"schema", "group", "head", "tree", "setup", "runner", "source", "tools", "observations",
                "bounds", "generated", "receipt", "guard", "positives", "intended_rejections"}
    for s, g, p, n in ((pos, "positive", 4, 0), (neg, "negative", 0, 3)):
        check(set(s) == skeleton and s["schema"] == "reply-group-summary-v1" and s["group"] == g,
              "wrong summary schema")
        check(s["head"] == head and s["tree"] == tree and s["runner"] == runner
              and s["source"] == fingerprint({**PINS, "runner": runner})
              and s["generated"] == GEN and s["bounds"] == fingerprint(BOUNDS), "wrong pinned summary")
        check(equal(s["positives"], p) and equal(s["intended_rejections"], n)
              and all(hexhash(s[k]) for k in ("setup", "tools", "observations", "receipt", "guard")),
              "wrong summary outcome")
    for k in ("head", "tree", "setup", "runner", "source", "tools", "observations", "bounds", "generated"):
        check(pos[k] == neg[k], "positive/negative identity mismatch: " + k)
    check(pos["receipt"] != neg["receipt"], "duplicate group receipt")
    return {"status": "bounded_reply_model_only", "head": head, "positive": 4, "intended_rejections": 3,
            "receipts": [pos["receipt"], neg["receipt"]], "physical_guards": [pos["guard"], neg["guard"]], "compiler_or_native_proof_credit": 0}

def main():
    a = argparse.ArgumentParser(description=__doc__)
    a.add_argument("--group", choices=["positive", "negative", "aggregate"], required=True)
    a.add_argument("--head", required=True)
    a.add_argument("--tree", required=True)
    a.add_argument("--runner", required=True)
    a.add_argument("--setup")
    a.add_argument("--guard")
    a.add_argument("--receipt")
    args = a.parse_args()
    check(OID.fullmatch(args.head) and OID.fullmatch(args.tree) and hexhash(args.runner), "bad reference")
    if args.group == "aggregate":
        check(os.environ["POS_RESULT"] == os.environ["NEG_RESULT"] == "success", "missing successful job")
        data = [os.environ[k] for k in ("POS_SUMMARY", "NEG_SUMMARY")]
        check(all(0 < len(v) <= 4096 for v in data), "missing or oversized summary")
        print(canonical(aggregate(args.head, args.tree, args.runner, *[decode(x) for x in data])))
    else:
        guard_bytes = tight_read(args.guard, 4096)
        guard = decode(guard_bytes)
        check(guard["ok"] is True and guard["reason"] is None and type(guard["samples"]) is int
              and guard["samples"] > 1 and type(guard["peak_filesystem_growth_bytes"]) is int
              and 0 <= guard["peak_filesystem_growth_bytes"] <= 3*1024**3
              and type(guard["minimum_disk_available_bytes"]) is int and guard["minimum_disk_available_bytes"] >= 10*1024**3
              and type(guard["minimum_ram_available_bytes"]) is int and guard["minimum_ram_available_bytes"] >= 4*1024**3
              and type(guard["elapsed_seconds"]) in (float, int) and 0 < guard["elapsed_seconds"] < 1020,
              "unqualified resource monitor")
        s = make_summary(args.group, tight_read(args.receipt, 49152), args.head, args.tree, args.setup, args.runner)
        s["guard"] = sha256(guard_bytes).hexdigest()
        line = canonical(s)
        check(len(line) <= 4096 and "\n" not in line, "oversized summary")
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write("summary=" + line + "\n")

if __name__ == "__main__":
    main()
