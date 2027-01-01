#!/usr/bin/env python3
"""Inert prospective final gate for the new wide-integer source pair only.

This file is not approved for actual reporting. Review the exact final runner,
preregistration, material core, workflow, monitor and receipt schema together
before changing REPORT_ACTUAL_ADMISSION. No verifier, import of runner code,
external command, raw log, or proof by provider status is used here.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import time

REPORT_ACTUAL_ADMISSION = False
LIVE_NS = 1020 * 1_000_000_000
MAX_GAP_NS = 3_000_000_000
MAX_HEARTBEAT_AGE_NS = 5_000_000_000
FINISH_WAIT_NS = 3_000_000_000
MIN_FREE = 10 * 1024**3
MIN_RAM = 4 * 1024**3
MAX_GROWTH = 3 * 1024**3
MAX_CAPTURE = 256 * 1024
MAX_RECEIPT = 16 * 1024
MAX_MARKER = 4096
MAX_MANIFEST = 4 * 1024**2
MAX_COMPRESSED = 512 * 1024**2
MAX_EXPANDED = 1024**3
MAX_MEMBER = 512 * 1024**2
MAX_BUNDLE_ENTRIES = 20000
MAX_SYSROOT_ENTRIES = 50000
MAX_SYSROOT_BYTES = 2 * 1024**3
BASE = "6dabd763c7ebce097fd9352755ac446e83395db66108cd0e4fc6b6014a99197a"
TREE = "570ba29410d3ef981d63758ff5016fa9cb42f274e8d2f1c664ca466696af0e06"
LOWER = "5d6bf05acdf86b44b096ed18ee79017678923c0b4fc9615f4dfe2fc9e76c87b0"
P = "wide_integer_addsub_projection.rs"
N = "wide_integer_addsub_projection_negative.rs"
CORE_FIXED = {
    P + ".in": "b4e1c10606ebcb21710d83af70a9c85439340a5b8b38618e4aafd54bd11768a8",
    N + ".in": "896af2ff70c0c1d9c66a8a184185086415353c393b5d1580c96efb39a79ae478",
    "gate.py": "d0e8e38265d71f61abc0380afffc73d35349c636c937f1b499feaaac3c39d3d5",
    "guard.py": "bb3d7437464fdd3e7128904c3590c5b89e56c509ff27acdca65f031460ef7698",
    "extract.py": "6f83476f624c9e36ba1bb7be2ffa95b35c6895611453008e7f31aaa5752b72c2",
}
TOOLCHAIN = "1.100.1-x86_64-unknown-linux-gnu"
BUNDLE_SHA = "5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75"
BUNDLE_POLICY = "observed_nonzero_le_cap_and_pinned_sha256"
BANNER_SHA = "924a8098221ad21a36b156cef59f54bb2581dec4996a3c9564cc7daead89a4e0"
BANNER = b"Verus\n  Version: 0.2026.12.27.fb52791\n  Profile: release\n  Platform: linux_x86_64\n  Toolchain: 1.100.1-x86_64-unknown-linux-gnu (overridden by environment variable RUSTUP_TOOLCHAIN)\n\n"
TOOL_FILES = {
    "verus": "e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8",
    "rust_verify": "94945514e48928efc2c1e3589d65debd7be7f51a7d8ef238ffa4988f4d534a21",
    "z3": "e583c4186a45e72411fa2cb2048401eed03f0f8e5f24694676a8f6271a50b765",
    "vstd.vir": "b9d17932cd505ad723e48c6afc95bd29845fa182aac294cd8c1bbadc092d73a0",
    "libvstd.rlib": "3f868322834bdfcb9989b329582d594a5fe608da26848717d1103e4ff571c461",
    "version.json": "e6714fd6284a22ba57280591473f072058c2a5ea2292566078622ed74caac5ea",
}
FLAGS = ["--crate-type", "lib", "--num-threads", "1", "--no-cheating", "--multiple-errors", "10"]
PROOFS = ["pack_exact", "split_exact", "wrap_add_exact", "wrap_sub_exact",
          "add_reference_exact", "sub_reference_exact", "magnitude_unique",
          "lowering_add", "lowering_sub", "lowering_slots", "carry_borrow_witnesses"]
FALSE_SPANS = [
    {"name": "wrong_add_carry", "line": 26, "column": 13},
    {"name": "wrong_sub_borrow", "line": 32, "column": 13},
    {"name": "wrong_sub_order", "line": 38, "column": 13},
    {"name": "wrong_result_order", "line": 45, "column": 13},
]
INTENDED = sorted(x["name"] for x in FALSE_SPANS)
OOM_KEYS = {"cgroup_oom", "cgroup_oom_kill", "system_oom_kill",
            "oom_cgroup_dev", "oom_cgroup_inode"}
RUST_PROBES = ["which_rustc", "which_cargo", "rustc_sysroot", "rustc_verbose", "cargo_verbose"]
SUCCESS_RECEIPT_KEYS = {
    "status", "pair_accepted", "compiler_complete", "proof_scope",
    "base", "tree", "lower_sha256", "material_core_sha256",
    "toolchain", "verus_bundle_sha256", "bundle_expected_bytes", "bundle_bytes_policy",
    "verus_required_files", "verus_banner_sha256", "sources", "flags",
    "count_minimum", "count_exact_preregistered", "controls", "isolated_default_mutable_roots",
    "outer_anchor_sha256", "outer_anchor_start_ns", "outer_device", "outer_monitor_final_required",
    "setup", "rust_probes", "stages", "last_stage",
    "standard_tools", "bundle_observed_bytes", "bundle_sha256_verified", "bundle_inventory",
    "rust_selection", "guard",
}
STAGES = {"admission", "anchor", "material_core", "prereg", "runner_receipt",
          "setup", "bundle_inventory", "rust_identity", "proof_pair", "marker",
          "monitor_finish", "monitor_receipt", "terminal_budget", "provider_ids",
          "unclassified"}


class Refused(RuntimeError):
    pass


def require(ok, stage):
    if not ok:
        raise Refused(stage)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def valid_hash(value):
    return type(value) is str and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def integer(value, low=0, high=None):
    return type(value) is int and value >= low and (high is None or value <= high)


def canon(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                       allow_nan=False) + "\n").encode("ascii")


def exact(a, b):
    # Distinguish true from 1, and false from 0.
    return canon(a) == canon(b)


def unique_json(raw):
    def pairs(values):
        out = {}
        for key, value in values:
            require(key not in out, "unclassified")
            out[key] = value
        return out
    def reject(_):
        raise Refused("unclassified")
    return json.loads(raw.decode("ascii"), object_pairs_hook=pairs, parse_constant=reject)


def read_regular(path, cap, stage, device=None, mode=None, health=None):
    path = path.absolute()
    require(path.parent.resolve(strict=True) == path.parent, stage)
    if health is not None:
        health()
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        before = os.fstat(fd)
        require(stat.S_ISREG(before.st_mode) and before.st_uid == os.geteuid()
                and (device is None or before.st_dev == device)
                and (mode is None or stat.S_IMODE(before.st_mode) == mode)
                and 0 < before.st_size <= cap, stage)
        raw = bytearray()
        while True:
            if health is not None:
                health()
            part = os.read(fd, min(65536, cap + 1 - len(raw)))
            if not part:
                break
            raw.extend(part)
            require(len(raw) <= cap, stage)
        after = os.fstat(fd)
        require((after.st_dev, after.st_ino, after.st_size) ==
                (before.st_dev, before.st_ino, before.st_size)
                and len(raw) == before.st_size, stage)
        return bytes(raw)
    finally:
        os.close(fd)
        if health is not None:
            health()


class Monitor:
    def __init__(self, anchor, external_sha, failure, final, exit_file):
        paths = [p.absolute() for p in (anchor, failure, final, exit_file)]
        self.anchor_path, self.failed, self.final, self.exit_file = paths
        self.control = self.anchor_path.parent
        require(all(p.parent == self.control for p in paths)
                and len(set(paths)) == len(paths)
                and self.control.resolve(strict=True) == self.control, "anchor")
        self.device = self.control.stat().st_dev
        self.finish = self.control / "finish"
        self.heartbeat = self.control / "heartbeat"
        self.raw = read_regular(self.anchor_path, 8192, "anchor", self.device, 0o600)
        require(valid_hash(external_sha) and sha(self.raw) == external_sha, "anchor")
        self.anchor_sha = external_sha
        a = unique_json(self.raw)
        require(type(a) is dict and set(a) == {"kind", "start_ns", "device", "initial"}
                and a["kind"] == "wide-integer-outer-v1" and canon(a) == self.raw
                and integer(a["device"]) and a["device"] == self.device
                and integer(a["start_ns"], 1, time.monotonic_ns()), "anchor")
        self.start = a["start_ns"]
        self.initial = a["initial"]
        require(type(self.initial) is dict
                and set(self.initial) == {"free", "used", "ram", "headroom", *OOM_KEYS}
                and all(integer(self.initial[k]) for k in ("used", *OOM_KEYS))
                and integer(self.initial["free"], MIN_FREE)
                and integer(self.initial["ram"], MIN_RAM)
                and (self.initial["headroom"] is None or
                     integer(self.initial["headroom"], MIN_RAM)), "anchor")
        self.last = self.start
        self.oom = {k: self.initial[k] for k in OOM_KEYS}
        self.live()

    def deadline(self):
        require(0 <= time.monotonic_ns() - self.start < LIVE_NS
                and not os.path.lexists(self.failed), "terminal_budget")

    def live(self):
        self.deadline()
        raw = read_regular(self.heartbeat, 32, "anchor", self.device, 0o600)
        require(re.fullmatch(rb"[0-9]{1,20}\n", raw) is not None, "anchor")
        stamp = int(raw)
        now = time.monotonic_ns()
        require(self.last <= stamp <= now and now - stamp <= MAX_HEARTBEAT_AGE_NS
                and now-self.start < LIVE_NS and not os.path.lexists(self.failed), "anchor")
        self.last = stamp

    def finish_and_validate(self):
        # The expensive validation finishes while the monitor is still
        # active. The finalizer requests one last healthy sample, then
        # waits only a bounded interval for monitor receipt and exit.
        self.live()
        require(not any(os.path.lexists(p) for p in (self.finish, self.final, self.exit_file)),
                "monitor_finish")
        fd = os.open(self.finish, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
        os.close(fd)
        stop = min(time.monotonic_ns() + FINISH_WAIT_NS, self.start + LIVE_NS)
        while not (self.final.is_file() and self.exit_file.is_file()):
            require(time.monotonic_ns() < stop and not os.path.lexists(self.failed),
                    "monitor_finish")
            self.live()
            time.sleep(min(0.05, max(0, (stop-time.monotonic_ns())/10**9)))
        self.deadline()
        exit_raw = read_regular(self.exit_file, 16, "monitor_receipt", self.device, 0o600)
        require(exit_raw == b"0\n", "monitor_receipt")
        guard_raw = read_regular(self.final, 4096, "monitor_receipt", self.device, 0o600)
        g = unique_json(guard_raw)
        require(type(g) is dict and set(g) == {
            "kind", "ok", "reason", "anchor_sha256", "start_ns", "device", "samples",
            "elapsed_ns", "max_sample_gap_ns", "minimum_free", "minimum_ram",
            "minimum_headroom", "peak_growth", "oom_initial", "oom_final"
        } and canon(g) == guard_raw and g["kind"] == "wide-integer-monitor-v1"
                and g["ok"] is True and g["reason"] is None
                and g["anchor_sha256"] == self.anchor_sha
                and exact(g["start_ns"], self.start) and exact(g["device"], self.device)
                and integer(g["samples"], 2)
                and integer(g["elapsed_ns"], 1, LIVE_NS - 1)
                and integer(g["max_sample_gap_ns"], 0, MAX_GAP_NS)
                and integer(g["minimum_free"], MIN_FREE, self.initial["free"])
                and integer(g["minimum_ram"], MIN_RAM, self.initial["ram"])
                and (g["minimum_headroom"] is None and self.initial["headroom"] is None
                     or integer(g["minimum_headroom"], MIN_RAM)
                     and (self.initial["headroom"] is None
                          or g["minimum_headroom"] <= self.initial["headroom"]))
                and integer(g["peak_growth"], 0, MAX_GROWTH)
                and exact(g["oom_initial"], self.oom)
                and exact(g["oom_final"], self.oom), "monitor_receipt")
        require(g["elapsed_ns"] <= time.monotonic_ns() - self.start,
                "monitor_receipt")
        self.deadline()
        return sha(guard_raw)


def verify_material(root, core_sha, runner_sha, mon):
    root = root.absolute()
    require(root.is_dir() and root.resolve(strict=True) == root
            and root.stat().st_dev == mon.device
            and valid_hash(core_sha) and valid_hash(runner_sha), "material_core")
    core_raw = read_regular(root / "material-core.json", 65536, "material_core",
                            mon.device, health=mon.live)
    require(sha(core_raw) == core_sha, "material_core")
    core = unique_json(core_raw)
    allowed = set(CORE_FIXED) | {"run.py", "prereg.json", "README.md"}
    require(type(core) is dict and set(core) == allowed
            and {p.name for p in root.iterdir()} == allowed | {"material-core.json"}
            and all(valid_hash(h) for h in core.values())
            and core["run.py"] == runner_sha
            and all(core[k] == v for k, v in CORE_FIXED.items()), "material_core")
    for name in sorted(allowed):
        raw = read_regular(root / name, 2 * 1024**2, "material_core", mon.device,
                           health=mon.live)
        require(sha(raw) == core[name], "material_core")
        if name == "prereg.json":
            prereg = unique_json(raw)
    require(prereg["base"]["head"] == BASE and prereg["base"]["tree"] == TREE
            and prereg["base"]["source_sha256"] == LOWER
            and exact(prereg["proof"]["positive_minimum"], 11)
            and prereg["proof"]["positive_exact"] is None
            and exact(prereg["proof"]["positive_functions"], PROOFS)
            and exact(prereg["proof"]["negative_false_spans"], FALSE_SPANS)
            and exact(prereg["proof"]["negative_expected_errors"], 4)
            and prereg["tools"]["rust"] == TOOLCHAIN
            and prereg["tools"]["bundle_sha256"] == BUNDLE_SHA
            and prereg["tools"]["banner_sha256"] == BANNER_SHA
            and prereg["tools"]["bundle_expected_bytes"] is None
            and prereg["tools"]["bundle_bytes_policy"] == BUNDLE_POLICY
            and exact(prereg["tools"]["flags"], FLAGS)
            and prereg["tools"]["verus_release"] == "0.2026.12.27.fb52791"
            and exact(prereg["bounds"]["hosted_outer_minutes"], 20)
            and exact(prereg["bounds"]["inner_minutes"], 17)
            and exact(prereg["bounds"]["initial_git_child_seconds"], [10,10,10])
            and exact(prereg["bounds"]["setup_child_seconds"], [360,180,120,30])
            and exact(prereg["bounds"]["rust_identity_probe_seconds"], 5)
            and exact(prereg["bounds"]["rust_identity_probe_count"], 5)
            and exact(prereg["bounds"]["remaining_live_reserve_seconds"], 60)
            and exact(prereg["bounds"]["total_known_child_budget_including_reserve_seconds"], 985)
            and exact(prereg["bounds"]["remaining_outer_preflight_and_rechecks_seconds"], 35)
            and exact(prereg["bounds"]["proof_child_seconds"], 90)
            and exact(prereg["bounds"]["minimum_free_gib"], 10)
            and exact(prereg["bounds"]["minimum_ram_gib"], 4)
            and exact(prereg["bounds"]["maximum_growth_gib"], 3)
            and exact(prereg["bounds"]["maximum_receipt_bytes"], MAX_RECEIPT)
            and exact(prereg["bounds"]["cleanup_in_child_seconds"], 2)
            and exact(prereg["bounds"]["proof_success_before_seconds"], 88)
            and exact(prereg["bounds"]["maximum_capture_bytes"], MAX_CAPTURE)
            and exact(prereg["bounds"]["maximum_compressed_bundle_bytes"], MAX_COMPRESSED)
            and exact(prereg["bounds"]["maximum_expanded_bundle_bytes"], MAX_EXPANDED)
            and exact(prereg["bounds"]["maximum_member_bytes"], MAX_MEMBER)
            and exact(prereg["bounds"]["maximum_bundle_entries"], MAX_BUNDLE_ENTRIES)
            and exact(prereg["bounds"]["maximum_bundle_manifest_bytes"], MAX_MANIFEST)
            and exact(prereg["bounds"]["maximum_rust_inventory_bytes"], MAX_SYSROOT_BYTES)
            and exact(prereg["bounds"]["maximum_rust_entries"], MAX_SYSROOT_ENTRIES)
            and exact(prereg["bounds"]["hash_chunk_bytes"], 4 * 1024**2)
            and prereg["receipt"]["actual_admission"] is True, "prereg")
    # Any change of the exact final source/schema/prereg requires review
    # and a new externally pinned material/runner/report identity.
    return prereg


def complete_capture(row, name, byte_key, hash_key):
    return (row.get("name") == name and exact(row.get("exit"), 0)
            and row.get("complete_capture") is True
            and integer(row.get(byte_key), 0, MAX_CAPTURE)
            and valid_hash(row.get(hash_key)))


def fingerprint(value):
    return (type(value) is dict and set(value) == {
        "selected_path_sha256", "canonical_path_sha256", "binary_sha256", "bytes"
    } and all(valid_hash(value[k]) for k in
              ("selected_path_sha256", "canonical_path_sha256", "binary_sha256"))
            and integer(value["bytes"], 1, MAX_MEMBER))


def verify_bundle(obj, manifest_path, mon):
    raw = read_regular(manifest_path, MAX_MANIFEST, "bundle_inventory", mon.device, 0o600,
                       health=mon.live)
    m = unique_json(raw)
    require(type(m) is dict and set(m) == {"bundle_sha256", "expanded_bytes", "entries", "synthetic_inventory"}
            and m["bundle_sha256"] == BUNDLE_SHA
            and exact(m["synthetic_inventory"], {"synthetic_accepts": 1, "synthetic_refusals": 16})
            and integer(m["expanded_bytes"], 1, MAX_EXPANDED)
            and type(m["entries"]) is list and 0 < len(m["entries"]) <= MAX_BUNDLE_ENTRIES,
            "bundle_inventory")
    paths = {}
    file_hashes = {}
    total = 0
    for i, row in enumerate(m["entries"]):
        if i % 64 == 0:
            mon.live()
        name = row["path"]
        require(type(name) is str and len(name) <= 512
                and re.fullmatch(r"[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*", name)
                and name.split("/")[0] == "verus-x86-linux"
                and all(x not in (".", "..") for x in name.split("/")) and name not in paths,
                "bundle_inventory")
        paths[name] = row["kind"]
        if row["kind"] == "dir":
            require(set(row) == {"path", "kind", "mode"} and exact(row["mode"], 0o700),
                    "bundle_inventory")
        else:
            require(row["kind"] == "file"
                    and set(row) == {"path", "kind", "mode", "bytes", "sha256"}
                    and (exact(row["mode"], 0o600) or exact(row["mode"], 0o700))
                    and integer(row["bytes"], 0, MAX_MEMBER) and valid_hash(row["sha256"]),
                    "bundle_inventory")
            file_hashes[name] = row["sha256"]
            total += row["bytes"]
            require(total <= MAX_EXPANDED, "bundle_inventory")
    require(canon(m) == raw and list(paths) == sorted(paths)
            and all(file_hashes.get("verus-x86-linux/" + name) == digest
                    for name, digest in TOOL_FILES.items())
            and paths.get("verus-x86-linux") == "dir" and total == m["expanded_bytes"]
            and all(paths.get("/".join(name.split("/")[:i])) == "dir"
                    for name in paths for i in range(1, len(name.split("/")))),
            "bundle_inventory")
    expect = {"sha256": sha(raw), "entries": len(paths), "expanded_bytes": total,
              "synthetic_inventory": {"synthetic_accepts": 1, "synthetic_refusals": 16}}
    require(exact(obj, expect), "bundle_inventory")
    return expect


def verify_rust(record):
    tools = record["standard_tools"]
    require(type(tools) is dict and set(tools) == {"git", "rustup", "curl", "python"}
            and all(fingerprint(t) for t in tools.values()), "rust_identity")
    probes = record["rust_probes"]
    require(type(probes) is list and len(probes) == len(RUST_PROBES)
            and all(set(p) == {"name","exit","raw_bytes","raw_sha256","complete_capture"}
                    and complete_capture(p, name, "raw_bytes", "raw_sha256")
                    and p["raw_bytes"] > 0 for p, name in zip(probes, RUST_PROBES)), "rust_identity")
    r = record["rust_selection"]
    require(type(r) is dict and set(r) == {
        "rustc", "cargo", "sysroot_path_sha256", "rustc_reported_release",
        "rustc_reported_host", "cargo_reported_version", "inventory"
    } and fingerprint(r["rustc"]) and fingerprint(r["cargo"])
            and valid_hash(r["sysroot_path_sha256"])
            and r["rustc_reported_release"] == "1.100.1"
            and r["rustc_reported_host"] == "x86_64-unknown-linux-gnu"
            and type(r["cargo_reported_version"]) is str
            and re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.]+)?", r["cargo_reported_version"]),
            "rust_identity")
    inv = r["inventory"]
    require(type(inv) is dict and set(inv) == {"sha256", "entries", "bytes"}
            and valid_hash(inv["sha256"])
            and integer(inv["entries"], 1, MAX_SYSROOT_ENTRIES)
            and integer(inv["bytes"], 1, MAX_SYSROOT_BYTES), "rust_identity")
    return inv["sha256"]


def verify_pair(record):
    stages = record["stages"]
    require(type(stages) is dict and set(stages) == {"positive","negative"}, "proof_pair")
    common = {"exit","raw_bytes","raw_sha256","complete_capture","accepted",
              "verified","errors","intended","note_count"}
    for mode in ("positive","negative"):
        s = stages[mode]
        negative = mode == "negative"
        require(type(s) is dict and set(s) == common
                and s["complete_capture"] is True and s["accepted"] is True
                and exact(s["exit"], 1 if negative else 0)
                and integer(s["verified"], 11)
                and exact(s["errors"], 4 if negative else 0)
                and exact(s["intended"], INTENDED if negative else [])
                and exact(s["note_count"], 0)
                and integer(s["raw_bytes"], 1, MAX_CAPTURE)
                and valid_hash(s["raw_sha256"]), "proof_pair")
    require(exact(stages["negative"]["verified"], stages["positive"]["verified"]), "proof_pair")
    return {mode: {k: stages[mode][k] for k in ("verified","errors","exit","intended")}
            for mode in ("positive","negative")}


def verify_runner_guard(g, mon):
    require(type(g) is dict and set(g) == {"minimum_free","minimum_ram","peak_growth",
                                        "oom_initial","oom_final"}
            and integer(g["minimum_free"], MIN_FREE, mon.initial["free"])
            and integer(g["minimum_ram"], MIN_RAM, mon.initial["ram"])
            and integer(g["peak_growth"], 0, MAX_GROWTH)
            and exact(g["oom_initial"], mon.oom) and exact(g["oom_final"], mon.oom),
            "runner_receipt")


def report(a):
    require(REPORT_ACTUAL_ADMISSION, "admission")
    mon = Monitor(a.anchor, a.anchor_sha256, a.monitor_failed, a.monitor, a.monitor_exit)
    prereg = verify_material(a.material_root, a.core_sha256, a.runner_sha256, mon)
    require(a.receipt.absolute().parent == a.marker.absolute().parent,
            "runner_receipt")
    rr = read_regular(a.receipt, MAX_RECEIPT, "runner_receipt", mon.device, 0o600,
                      health=mon.live)
    r = unique_json(rr)
    require(type(r) is dict and set(r) == SUCCESS_RECEIPT_KEYS
            and (json.dumps(r, sort_keys=True, indent=2, ensure_ascii=True, allow_nan=False) + "\n").encode("ascii") == rr
            and r["status"] == "strict_source_pair_accepted"
            and r["pair_accepted"] is True and r["compiler_complete"] is False
            and r["proof_scope"] == "pure source-derived add/sub128 projection only"
            and r["last_stage"] == "complete_pair"
            and "capture_failure" not in r and "reason" not in r
            and r["base"] == BASE and r["tree"] == TREE and r["lower_sha256"] == LOWER
            and r["material_core_sha256"] == a.core_sha256
            and r["toolchain"] == TOOLCHAIN and r["verus_bundle_sha256"] == BUNDLE_SHA
            and r["bundle_expected_bytes"] is None and r["bundle_bytes_policy"] == BUNDLE_POLICY
            and integer(r["bundle_observed_bytes"], 1, MAX_COMPRESSED)
            and r["bundle_sha256_verified"] == BUNDLE_SHA
            and exact(r["verus_required_files"], TOOL_FILES)
            and r["verus_banner_sha256"] == BANNER_SHA
            and exact(r["sources"], {P: CORE_FIXED[P+".in"], N: CORE_FIXED[N+".in"]})
            and exact(r["flags"], FLAGS) and exact(r["count_minimum"], 11)
            and r["count_exact_preregistered"] is None
            and exact(r["isolated_default_mutable_roots"], ["home","cargo","rustup","tmp"])
            and r["outer_anchor_sha256"] == mon.anchor_sha
            and exact(r["outer_anchor_start_ns"], mon.start)
            and exact(r["outer_device"], mon.device)
            and r["outer_monitor_final_required"] is True, "runner_receipt")
    require(exact(r["controls"], {
        "synthetic_parser_accepts":2,"synthetic_parser_refusals":17,
        "synthetic_capture_accepts":1,"synthetic_capture_refusals":5,
        "synthetic_guard_accepts":1,"synthetic_guard_refusals":11,
        "actual_invocations":0,"proof_credit":0
    }), "runner_receipt")
    setup = r["setup"]
    require(type(setup) is list and len(setup) == 4 and
            all(set(row) == {"name","exit","bytes","sha256","complete_capture"}
                and complete_capture(row, name, "bytes", "sha256")
                for row, name in zip(setup, ("rustup","download","extract","version")))
            and setup[-1]["sha256"] == BANNER_SHA
            and exact(setup[-1]["bytes"], len(BANNER)), "setup")
    verify_runner_guard(r["guard"], mon)
    bundle = verify_bundle(r["bundle_inventory"], a.bundle_inventory, mon)
    sysroot_sha = verify_rust(r)
    pair = verify_pair(r)
    marker_raw = read_regular(a.marker, MAX_MARKER, "marker", mon.device, 0o600,
                              health=mon.live)
    marker = unique_json(marker_raw)
    expected_marker = {
        "status": "strict_source_pair_accepted", "pair_accepted": True,
        "receipt_bytes": len(rr), "receipt_sha256": sha(rr), "outer_monitor_final_required": True,
        **pair,
    }
    require(exact(marker, expected_marker) and canon(marker) == marker_raw, "marker")
    commit = os.environ.get("GITHUB_SHA","")
    run_id = os.environ.get("GITHUB_RUN_ID","")
    attempt = os.environ.get("GITHUB_RUN_ATTEMPT","")
    require(re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", commit) is not None
            and re.fullmatch(r"[0-9]{1,20}", run_id) is not None
            and re.fullmatch(r"[0-9]{1,10}", attempt) is not None, "provider_ids")
    # No verifier or artifact download. Verify all expensive evidence while
    # the monitor is still alive, then request its final healthy sample.
    mon.live()
    guard_sha = mon.finish_and_validate()
    mon.deadline()
    result = {
        "status":"bounded_source_projection_outer_gate_candidate",
        "provider_terminal_success_required":True, "compiler_or_native_proof_credit":0,
        "global_or_imported_proof_credit":0,
        "credit_scope":"one new source pair only; observed verified units are not imported/new coverage counts",
        "scope":"pure source-derived add/sub128 projection only",
        **pair,
        "head":commit,"run_id":run_id,"run_attempt":attempt,"base":BASE,"tree":TREE,
        "core_sha256":a.core_sha256,"runner_sha256":a.runner_sha256,
        "proof_receipt_sha256":sha(rr),"proof_receipt_bytes":len(rr),
        "marker_sha256":sha(marker_raw),"outer_anchor_sha256":mon.anchor_sha,
        "outer_monitor_sha256":guard_sha,"bundle_sha256":BUNDLE_SHA,
        "bundle_observed_bytes":r["bundle_observed_bytes"],
        "bundle_inventory_sha256":bundle["sha256"],"sysroot_inventory_sha256":sysroot_sha,
    }
    mon.deadline()
    print("IGATA_WIDE_INTEGER_OUTER_CANDIDATE " + canon(result).decode("ascii").rstrip("\n"),
          flush=True)
    mon.deadline()
    # Any provider failure or subsequent cancellation still voids acceptance.
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--material-root", type=Path, required=True)
    parser.add_argument("--core-sha256", required=True)
    parser.add_argument("--runner-sha256", required=True)
    parser.add_argument("--bundle-inventory", type=Path, required=True)
    parser.add_argument("--anchor", type=Path, required=True)
    parser.add_argument("--anchor-sha256", required=True)
    parser.add_argument("--monitor", type=Path, required=True)
    parser.add_argument("--monitor-exit", type=Path, required=True)
    parser.add_argument("--monitor-failed", type=Path, required=True)
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument("--marker", type=Path, required=True)
    a = parser.parse_args()
    try:
        return report(a)
    except Exception as exc:
        stage = str(exc) if isinstance(exc, Refused) else "unclassified"
        print("IGATA_WIDE_INTEGER_OUTER_REFUSED " + (stage if stage in STAGES else "unclassified"),
              flush=True)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
