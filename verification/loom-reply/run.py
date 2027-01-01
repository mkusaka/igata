#!/usr/bin/env python3
"""Strict, independent bounded Loom Reply group receipt (no raw log export).

Source-only candidate. Run only in the separately approved isolated setup.
The setup, including locked fetch, is outside this offline runner.
The group receipt does not claim a whole-model or native proof.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import selectors
import shutil
import signal
import subprocess
import sys
import time
import tomllib

REL = Path("verification/loom-reply")
PINS = {
    "src/worker.in": "8ad0adc62e9f02880500b5bbf9f2d5e7fb1c2751ab0f44ba83fd2fa3c5e1229e",
    str(REL / "build.rs"): "099070f10fe45ab6f49ca8458b7766c7547a47988f82b8f2a881e56019e9f9ef",
    str(REL / "Cargo.toml"): "8eea80004da20becf3cd530acbd8f1fcbeea1028ce1559c03fb611c0e386d708",
    str(REL / "Cargo.lock"): "0feba95d16f4b0117b70e292894108145bd1fae6873db194ad3bacb3e4e1a79d",
    str(REL / "tests/reply.rs"): "91a23a638342331e265ba8375d4dc6043c778de22b1cc1d7aaafdbc7e603e663",
}
GENERATED = "0e0ff1c48a9bcc5668ae79801befe73dcbc9cbdeb8a484e049963befa6364e4b"
TOOLCHAIN = "1.101.0-x86_64-unknown-linux-gnu"
MOLD = "552ce17739dc46c89f092a37b61bd38caa98305d80b3abdd8a0fde6aef58b5cc"
LOOM_CHECKSUM = "f1611ddbf89dc6ae42cfbd51fc207836140130257646eab8d6d2fb16577db2d2"
CHILD_SECONDS = 240
LIVE_SECONDS = 17 * 60
RESERVE_SECONDS = 60
POSTFLIGHT_REPORT_SECONDS = 15
CLEANUP_SECONDS = 2
CAPTURE_BYTES = 256 * 1024
TOOL_PROBE_SECONDS = 6
HEARTBEAT_MAX_AGE_SECONDS = 5
SOURCE_GUARD_SECONDS = 3
TOOL_HASH_SECONDS = 8
GENERATED_GUARD_SECONDS = 2
CHILD_VALIDATION_SECONDS = 5
POSITIVE = {
    "pa::": ("pa::complete_first", "pa::race"),
    "pb::": ("pb::register_first", "pb::replacement"),
}
NEGATIVE = {
    "negative::lost_wake": (242, 13, "REPLY_MUTANT_LOST_WAKE", "0", "1"),
    "negative::wrong_value": (254, 13, "REPLY_MUTANT_WRONG_VALUE", "Ready(Ok([999]))", "Ready(Ok([42]))"),
    "negative::stale_waker": (271, 13, "REPLY_MUTANT_STALE_WAKER", "0", "1"),
}
SUMMARY = re.compile(r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [0-9]+(?:\.[0-9]+)?s")
BOUNDS = dict(max_threads=3, max_branches=1000, max_permutations=None,
              preemption_bound=None, max_duration=None, checkpoint_file=None,
              expect_explicit_explore=False)


class GateError(ValueError):
    pass


def require(test, reason):
    if not test:
        raise GateError(reason)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check_guard(deadline, health_check):
    require(time.monotonic() < deadline, "material_guard_deadline_exceeded")
    require(health_check(), "health_guard_failed")


def file_digest(path: Path, deadline, health_check) -> str:
    check_guard(deadline, health_check)
    require(path.is_file() and not path.is_symlink(), "missing_or_symlink_file")
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            check_guard(deadline, health_check)
            block = f.read(1024 * 1024)
            if not block:
                break
            h.update(block)
    check_guard(deadline, health_check)
    return h.hexdigest()


def source_identity(repo, runner, runner_sha, deadline, health_check):
    deadline = min(deadline, time.monotonic() + SOURCE_GUARD_SECONDS)
    receipt = {name: file_digest(repo / name, deadline, health_check) for name in PINS}
    require(receipt == PINS, "source_pin_mismatch")
    receipt["runner"] = file_digest(runner, deadline, health_check)
    require(receipt["runner"] == runner_sha, "runner_pin_mismatch")
    manifest = tomllib.loads((repo / REL / "Cargo.toml").read_text())
    lock = tomllib.loads((repo / REL / "Cargo.lock").read_text())
    require(manifest.get("dev-dependencies") == {"loom": "=0.7.3"}
            and not manifest.get("dependencies") and "workspace" in manifest,
            "proof_only_manifest_mismatch")
    packages = lock["package"]
    registry = [p for p in packages if p.get("source", "").startswith("registry+")]
    loom = [p for p in registry if p["name"] == "loom"]
    require(len(packages) == 27 and len(registry) == 26
            and all(re.fullmatch("[0-9a-f]{64}", p.get("checksum", "")) for p in registry)
            and len(loom) == 1 and loom[0]["version"] == "0.7.3"
            and loom[0]["checksum"] == LOOM_CHECKSUM, "locked_package_identity_mismatch")
    check_guard(deadline, health_check)
    return receipt


def generated_identity(target, deadline, health_check):
    deadline = min(deadline, time.monotonic() + GENERATED_GUARD_SECONDS)
    candidates = []
    for root, dirs, files in os.walk(target, followlinks=False):
        check_guard(deadline, health_check)
        if "actual_reply.rs" in files:
            candidates.append(Path(root) / "actual_reply.rs")
            require(len(candidates) == 1, "generated_extraction_count_mismatch")
    require(len(candidates) == 1, "generated_extraction_count_mismatch")
    got = file_digest(candidates[0], deadline, health_check)
    require(got == GENERATED, "generated_extraction_hash_mismatch")
    return got


def parse_case(selector, exit_code, output):
    # Never expose the raw output. A malformed or unfamiliar format is
    # unverified; there is no fallback to the process exit code alone.
    require("\x1b" not in output and "\x00" not in output, "unclean_test_output")
    lines = output.splitlines()
    starts = [i for i, line in enumerate(lines) if re.fullmatch(r"running \d+ tests?", line)]
    ends = [i for i, line in enumerate(lines) if SUMMARY.fullmatch(line)]
    require(len(starts) == len(ends) == 1 and starts[0] < ends[0], "test_run_shape")
    n = starts[0]
    end = ends[0]
    counts = SUMMARY.fullmatch(lines[end]).groups()
    body = "\n".join(lines[n + 1:end]).strip()
    launch = [line for line in lines[:n] if re.match(r"^\s*Running tests/reply\.rs \(", line)]
    require(len(launch) == 1, "wrong_test_target")
    if selector in POSITIVE:
        tests = POSITIVE[selector]
        require(exit_code == 0 and lines[n] == "running 2 tests"
                and counts == ("ok", "2", "0", "0", "0", "5"), "positive_summary")
        require(body.splitlines() == [f"test {name} ... ok" for name in tests]
                and "panicked at " not in output
                and not any(line.strip() for line in lines[end + 1:]), "positive_test_inventory")
        return {"tests": list(tests), "passed": 2, "failed": 0, "ignored": 0, "filtered": 5}
    require(selector in NEGATIVE, "unknown_test_selector")
    row, col, marker, left, right = NEGATIVE[selector]
    require(exit_code == 101 and lines[n] == "running 1 test"
            and counts == ("FAILED", "0", "1", "0", "0", "6"), "negative_summary")
    # Expected Rust 1.101.0 libtest nocapture block, with optional numeric
    # thread id and optional standard backtrace hint. All other panics,
    # compile errors, skipped tests, and unfamiliar shapes are rejected.
    panic = (re.escape(f"test {selector} ...") + r"[ \t]*\n"
             + r"\n?thread '" + re.escape(selector) + r"'(?: \(\d+\))? panicked at "
             + re.escape(f"tests/reply.rs:{row}:{col}:") + r"\n"
             + re.escape("assertion " + chr(96) + "left == right" + chr(96) + " failed: " + marker)
             + r"\n[ \t]*left:[ \t]*" + re.escape(left)
             + r"\n[ \t]*right:[ \t]*" + re.escape(right)
             + r"\n(?:note: run with .* environment variable to display a backtrace\n)?"
             + r"FAILED\n\nfailures:\n\nfailures:\n[ \t]+"
             + re.escape(selector))
    require(re.fullmatch(panic, body) is not None and output.count("panicked at ") == 1,
            "negative_intended_assertion_mismatch")
    tail = [line for line in lines[end + 1:] if line.strip()]
    require(tail == ["error: test failed, to rerun pass " + chr(96) + "--test reply" + chr(96)],
            "negative_cargo_failure_tail")
    return {"tests": [selector], "passed": 0, "failed": 1, "ignored": 0, "filtered": 6,
            "rejection": {"source": f"tests/reply.rs:{row}:{col}", "marker": marker,
                          "left": left, "right": right, "panics": 1}}



def parser_selfcheck():
    # Synthetic format checks are not Loom executions or evidence.
    # Catch common vacuous-success regressions before starting Cargo.
    launch = "     Running tests/reply.rs (target/debug/deps/reply-example)\n\n"
    for selector, names in POSITIVE.items():
        valid = launch + "running 2 tests\n" + "".join(f"test {name} ... ok\n" for name in names)
        valid += "\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.01s\n"
        require(parse_case(selector, 0, valid)["passed"] == 2, "parser_selfcheck_positive")
        for code, bad in ((101, valid), (0, valid.replace("2 passed", "1 passed")),
                          (0, valid.replace(names[0], "unexpected")),
                          (0, valid.replace("0 ignored", "1 ignored"))):
            try:
                parse_case(selector, code, bad)
            except GateError:
                continue
            raise GateError("parser_selfcheck_false_positive")
    for selector, (row, col, marker, left, right) in NEGATIVE.items():
        valid = launch + f"running 1 test\ntest {selector} ... \n"
        valid += f"thread '{selector}' (123) panicked at tests/reply.rs:{row}:{col}:\n"
        valid += ("assertion " + chr(96) + "left == right" + chr(96) + " failed: " + marker + "\n"
                  + f"  left: {left}\n right: {right}\nFAILED\n\nfailures:\n\nfailures:\n    {selector}\n\n"
                  + "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s\n"
                  + "error: test failed, to rerun pass " + chr(96) + "--test reply" + chr(96) + "\n")
        require(parse_case(selector, 101, valid)["failed"] == 1, "parser_selfcheck_negative")
        for code, bad in ((0, valid), (101, valid.replace(marker, "unexpected")),
                          (101, valid.replace(f":{row}:{col}:", ":1:1:")),
                          (101, valid.replace(f"right: {right}", "right: unexpected")),
                          (101, valid.replace("0 ignored", "1 ignored")),
                          (101, valid + "\nother panic panicked at somewhere\n"),
                          (101, valid.replace("Running tests/reply.rs", "Running unrelated.rs"))):
            try:
                parse_case(selector, code, bad)
            except GateError:
                continue
            raise GateError("parser_selfcheck_false_negative")


def environment(target):
    # Deliberately avoid inherited LOOM_*, Rust wrappers, flags, target
    # overrides, and test environment; only the standard isolated setup.
    env = {k: os.environ[k] for k in ("PATH", "HOME", "RUSTUP_HOME", "CARGO_HOME")}
    for k in ("RUSTUP_HOME", "CARGO_HOME"):
        require(Path(env[k]).is_dir(), "isolated_tool_home_missing")
    require(Path(env["RUSTUP_HOME"]).resolve() != Path(env["CARGO_HOME"]).resolve()
            and Path(env["RUSTUP_HOME"]).resolve() != (Path(env["HOME"]) / ".rustup").resolve()
            and Path(env["CARGO_HOME"]).resolve() != (Path(env["HOME"]) / ".cargo").resolve(),
            "not_isolated_tool_homes")
    for name in ("config", "config.toml"):
        require(not (Path(env["CARGO_HOME"]) / name).exists(), "ambient_cargo_configuration")
    env.update(LC_ALL="C.UTF-8", LANG="C.UTF-8", RUSTUP_TOOLCHAIN=TOOLCHAIN,
               RUSTFLAGS="-C link-arg=-fuse-ld=mold", CARGO_TARGET_DIR=str(target),
               CARGO_TERM_COLOR="never", CARGO_BUILD_JOBS="1", CARGO_INCREMENTAL="0",
               CARGO_NET_OFFLINE="true", RUST_BACKTRACE="0", RUST_LIB_BACKTRACE="0")
    return env



def bounded_capture(argv, cwd, env, seconds, monotonic_deadline, health_check=None):
    """Capture at most CAPTURE_BYTES; never wait unboundedly for EOF/reap."""
    start = time.monotonic()
    hard_stop = min(start + seconds, monotonic_deadline)
    stop = hard_stop - CLEANUP_SECONDS
    data = bytearray()
    observed = 0
    eof = False
    reason = None
    timed_out = False
    reaped = False
    group_gone = False
    exit_code = None
    p = None

    def group_exists(pid):
        try:
            os.killpg(pid, 0)
            return True
        except ProcessLookupError:
            return False
        except OSError:
            # Unknown group state is not proof of quiescence.
            return True

    healthy = health_check if health_check is not None else (lambda: True)
    if stop <= start:
        reason = "subprocess_budget_exhausted"
    elif not healthy():
        reason = "health_guard_failed"
    else:
        try:
            p = subprocess.Popen(argv, cwd=cwd, env=env, stdout=subprocess.PIPE,
                                 stderr=subprocess.STDOUT, start_new_session=True)
            fd = p.stdout.fileno()
            os.set_blocking(fd, False)
            with selectors.DefaultSelector() as sel:
                sel.register(fd, selectors.EVENT_READ)
                while not eof:
                    if not healthy():
                        reason = "health_guard_failed"
                        break
                    remaining = stop - time.monotonic()
                    if remaining <= 0:
                        timed_out = True
                        reason = "subprocess_timeout"
                        break
                    events = sel.select(timeout=min(remaining, 0.25))
                    if not events:
                        continue
                    try:
                        block = os.read(fd, min(65536, CAPTURE_BYTES + 1 - len(data)))
                    except BlockingIOError:
                        continue
                    if not block:
                        eof = True
                        break
                    observed += len(block)
                    data.extend(block[:CAPTURE_BYTES - len(data)])
                    if observed > CAPTURE_BYTES:
                        reason = "output_limit_exceeded"
                        break
            while reason is None and not reaped:
                if not healthy():
                    reason = "health_guard_failed"
                    break
                remaining = stop - time.monotonic()
                if remaining <= 0:
                    timed_out = True
                    reason = "subprocess_timeout"
                    break
                try:
                    exit_code = p.wait(timeout=min(0.25, remaining))
                    reaped = True
                    group_gone = not group_exists(p.pid)
                    if not group_gone:
                        reason = "subprocess_group_survived"
                except subprocess.TimeoutExpired:
                    continue
        except (OSError, ValueError):
            reason = "subprocess_launch_or_capture_error"
        finally:
            if p is not None:
                if reason is not None:
                    # Only this newly created session/process group. Do not
                    # attempt an unbounded communicate/drain after killing it.
                    cleanup_end = min(time.monotonic() + CLEANUP_SECONDS, hard_stop)
                    try:
                        os.killpg(p.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    except OSError:
                        reason = "subprocess_group_kill_error"
                    if p.stdout is not None:
                        p.stdout.close()
                    try:
                        exit_code = p.wait(timeout=max(0.0, cleanup_end - time.monotonic()))
                        reaped = True
                    except subprocess.TimeoutExpired:
                        reason = "subprocess_not_reaped"
                    while time.monotonic() < cleanup_end and group_exists(p.pid):
                        time.sleep(min(0.02, max(0, cleanup_end - time.monotonic())))
                    group_gone = not group_exists(p.pid)
                    if not group_gone:
                        reason = "subprocess_group_not_gone"
                elif p.stdout is not None:
                    p.stdout.close()
    if time.monotonic() > hard_stop:
        reason = "subprocess_hard_deadline_exceeded"
        timed_out = True
    # A prefix is never called a complete raw output. If the capture reached
    # EOF without overflow its digest covers the complete captured stream.
    raw = bytes(data)
    complete = eof and observed <= CAPTURE_BYTES
    return {
        "exit": exit_code, "elapsed_seconds": round(time.monotonic() - start, 3),
        "timed_out": timed_out,
        "capture_reason": reason, "output_complete": complete,
        "output_bytes": len(raw), "output_observed_at_least": observed,
        "output_sha256": digest(raw) if complete else None,
        "output_prefix_sha256": None if complete else digest(raw),
        "process_reaped": reaped, "group_gone": group_gone,
    }, raw


def capture_ok(meta):
    return (meta["capture_reason"] is None and not meta["timed_out"]
            and meta["output_complete"] and meta["process_reaped"] and meta["group_gone"])


def tool_identity(env, cwd, probes, deadline, health_check):
    # Resolve already installed binaries; no rustup toolchain install or
    # cargo fetch may be performed by this runner.
    rustup = shutil.which("rustup", path=env["PATH"])
    mold = shutil.which("mold", path=env["PATH"])
    require(rustup is not None and mold is not None, "pinned_tool_missing")

    def query(label, argv):
        meta, raw = bounded_capture(argv, cwd, env, TOOL_PROBE_SECONDS, deadline, health_check)
        probes.append(dict(meta, stage=label))
        require(capture_ok(meta), "tool_probe_capture_failed")
        require(meta["exit"] == 0, "tool_probe_nonzero")
        return raw.decode("utf-8").strip()

    rustc = Path(query("resolve_rustc", [rustup, "which", "--toolchain", TOOLCHAIN, "rustc"])).resolve()
    cargo = Path(query("resolve_cargo", [rustup, "which", "--toolchain", TOOLCHAIN, "cargo"])).resolve()
    expected_root = (Path(env["RUSTUP_HOME"]) / "toolchains" / TOOLCHAIN).resolve()
    require(rustc == expected_root / "bin/rustc" and cargo == expected_root / "bin/cargo",
            "wrong_toolchain_path")
    rustv = query("rustc_version", [str(rustc), "-Vv"])
    cargov = query("cargo_version", [str(cargo), "-Vv"])
    mold = Path(mold).resolve()
    moldv = query("mold_version", [str(mold), "--version"])
    def exact_field(value, label, pattern):
        found = [line[len(label):] for line in value.splitlines() if line.startswith(label)]
        require(len(found) == 1 and re.fullmatch(pattern, found[0]) is not None,
                "tool_version_field_mismatch")
        return found[0]

    rust_release = exact_field(rustv, "release: ", r"1\.101\.0")
    rust_host = exact_field(rustv, "host: ", r"x86_64-unknown-linux-gnu")
    rust_commit = exact_field(rustv, "commit-hash: ", r"[0-9a-f]{40}|[0-9a-f]{64}")
    cargo_release = exact_field(cargov, "release: ", r"1\.101\.0")
    cargo_host = exact_field(cargov, "host: ", r"x86_64-unknown-linux-gnu")
    cargo_commit = exact_field(cargov, "commit-hash: ", r"[0-9a-f]{40}|[0-9a-f]{64}")
    hash_deadline = min(deadline, time.monotonic() + TOOL_HASH_SECONDS)
    require(re.match(r"^mold 3\.1\.0(?:\s|$)", moldv)
            and file_digest(mold, hash_deadline, health_check) == MOLD,
            "tool_identity_mismatch")
    ld_mold = shutil.which("ld.mold", path=env["PATH"])
    require(ld_mold is not None and file_digest(Path(ld_mold).resolve(), hash_deadline, health_check) == MOLD,
            "mold_linker_alias_pin_mismatch")
    tools = {"rustc_version": rust_release, "rustc_host": rust_host, "rustc_commit": rust_commit,
             "cargo_version": cargo_release, "cargo_host": cargo_host, "cargo_commit": cargo_commit,
             "mold_version": "3.1.0", "rustc_sha256": file_digest(rustc, hash_deadline, health_check),
             "cargo_sha256": file_digest(cargo, hash_deadline, health_check),
             "rustup_sha256": file_digest(Path(rustup).resolve(), hash_deadline, health_check),
             "mold_sha256": MOLD, "ld_mold_sha256": MOLD}
    return cargo, rustc, tools


def command(cargo, repo, target, env, selector, deadline, health_check):
    cmd = [str(cargo), "test", "--manifest-path", str(repo / REL / "Cargo.toml"),
           "--locked", "--offline", "--test", "reply", "--",
           "--nocapture", "--test-threads=1"]
    if selector in NEGATIVE:
        cmd += ["--ignored", "--exact"]
    cmd += [selector]
    # Full 240s includes its own 2s reserved cleanup; no overcap accepted.
    require(deadline - time.monotonic() >= CHILD_SECONDS,
            "insufficient_full_child_budget")
    meta, raw = bounded_capture(cmd, repo / REL, env, CHILD_SECONDS, deadline, health_check)
    meta["cargo_exit"] = meta.pop("exit")
    meta["selector"] = selector
    return meta, raw



def guard_healthy(latch: Path, heartbeat: Path) -> bool:
    # Outer approved monitor atomically refreshes its monotonic heartbeat
    # only when all resource/OOM guards are healthy. A missing/failed/stale
    # monitor is not healthy. The latch is never cleared during a group.
    try:
        if (latch.exists() or latch.is_symlink() or heartbeat.is_symlink()
                or not heartbeat.is_file()):
            return False
        with heartbeat.open("rb") as f:
            data = f.read(129)
        if not data or len(data) > 128 or not re.fullmatch(rb"[0-9]+(?:\.[0-9]+)?\n?", data):
            return False
        stamp = float(data)
        return math.isfinite(stamp) and -0.1 <= time.monotonic() - stamp <= HEARTBEAT_MAX_AGE_SECONDS
    except (OSError, ValueError):
        return False


def run(args):
    repo = args.repo.absolute()
    target = args.target.absolute()
    runner = Path(__file__).resolve(strict=True)
    # Convert the external setup-start wall timestamp once to an absolute
    # monotonic budget. Never reset the clock between children.
    remaining = args.job_started_epoch + LIVE_SECONDS - time.time()
    deadline = time.monotonic() + remaining
    work_deadline = deadline - RESERVE_SECONDS
    postflight_deadline = deadline - POSTFLIGHT_REPORT_SECONDS
    selectors = list(POSITIVE if args.group == "positive" else NEGATIVE)
    health = lambda: guard_healthy(args.guard_latch, args.guard_heartbeat)
    receipt = {
        "schema": "igata-loom-reply-group-v3",
        "group": args.group, "status": "unverified", "global_credit": 0,
        "bounds": BOUNDS, "child_timeout_seconds": CHILD_SECONDS,
        "live_limit_seconds": LIVE_SECONDS, "report_reserve_seconds": RESERVE_SECONDS,
        "capture_limit_bytes": CAPTURE_BYTES, "cleanup_timeout_seconds": CLEANUP_SECONDS,
        "postflight_report_seconds": POSTFLIGHT_REPORT_SECONDS,
        "probe_timeout_seconds": TOOL_PROBE_SECONDS,
        "heartbeat_max_age_seconds": HEARTBEAT_MAX_AGE_SECONDS,
        "source_guard_seconds": SOURCE_GUARD_SECONDS, "tool_hash_seconds": TOOL_HASH_SECONDS,
        "generated_guard_seconds": GENERATED_GUARD_SECONDS,
        "child_validation_seconds": CHILD_VALIDATION_SECONDS,
        "child_execution_cutoff_seconds": CHILD_SECONDS - CLEANUP_SECONDS,
        "probe_execution_cutoff_seconds": TOOL_PROBE_SECONDS - CLEANUP_SECONDS,
        "job_started_epoch": args.job_started_epoch,
        "python_version": list(sys.version_info[:3]),
        "stage": "initial", "source_before": None, "source_after": None,
        "tools_before": None, "tools_after": None, "tool_probes_before": [],
        "tool_probes_after": [],
        "generated_sha256": None,
        "children": [{"selector": s, "status": "not_run"} for s in selectors],
    }

    def record():
        # Outputs contain only structured fixed fields, never raw logs.
        tmp = args.receipt.with_name(args.receipt.name + ".new")
        with tmp.open("x", encoding="utf-8") as f:
            json.dump(receipt, f, sort_keys=True, indent=2)
            f.write("\n")
        tmp.replace(args.receipt)

    require(not args.receipt.exists() and not args.receipt.is_symlink(),
            "receipt_already_exists")
    record()
    try:
        require(not target.exists() and not target.is_symlink(), "target_not_fresh")
        require(re.fullmatch(r"[0-9a-f]{64}", args.runner_sha256), "missing_runner_pin")
        require(0 <= time.time() - args.job_started_epoch < LIVE_SECONDS,
                "invalid_job_start_or_exhausted_live_budget")
        # No shortening of child timeout to fit the remaining reservation.
        require(work_deadline - time.monotonic() >= CHILD_SECONDS + SOURCE_GUARD_SECONDS + CHILD_VALIDATION_SECONDS,
                "insufficient_full_child_budget")
        receipt["stage"] = "resource_guard_preflight"
        require(health(), "health_guard_failed")
        receipt["stage"] = "parser_selfcheck"
        parser_selfcheck()
        receipt["stage"] = "source_preflight"
        require(repo.is_dir(), "repo_directory_missing")
        receipt["source_before"] = source_identity(repo, runner, args.runner_sha256, work_deadline, health)
        receipt["stage"] = "isolated_environment"
        env = environment(target)
        receipt["stage"] = "tool_preflight"
        cargo, rustc, tools = tool_identity(env, repo / REL, receipt["tool_probes_before"], work_deadline, health)
        env["RUSTC"] = str(rustc)
        receipt["tools_before"] = tools
        record()
        receipt["stage"] = "children"
        for child, selector in zip(receipt["children"], selectors):
            child["stage"] = "full_budget"
            if work_deadline - time.monotonic() < CHILD_SECONDS + SOURCE_GUARD_SECONDS + CHILD_VALIDATION_SECONDS:
                child.update(status="not_run", reason="insufficient_full_child_budget")
                record()
                continue
            try:
                # Identity changed => do not run the affected child.
                child["stage"] = "resource_guard_before"
                require(health(), "health_guard_failed")
                child["stage"] = "source_before"
                require(source_identity(repo, runner, args.runner_sha256,
                                        work_deadline - CHILD_SECONDS - CHILD_VALIDATION_SECONDS,
                                        health) == receipt["source_before"], "source_changed_before_child")
                child["stage"] = "cargo_test"
                try:
                    meta, raw = command(cargo, repo, target, env, selector, work_deadline - CHILD_VALIDATION_SECONDS, health)
                except OSError:
                    child.update(cargo_exit=None, output_bytes=0, output_sha256=None,
                                 output_complete=False, timed_out=False, process_reaped=False,
                                 group_gone=False, capture_reason="child_launch_error")
                    raise GateError("child_launch_error") from None
                child.update(meta)
                require(capture_ok(meta), "child_capture_failed")
                require(meta["elapsed_seconds"] <= CHILD_SECONDS, "child_hard_deadline_exceeded")
                validation_deadline = min(work_deadline, time.monotonic() + CHILD_VALIDATION_SECONDS)
                child["stage"] = "parse"
                child["parsed"] = parse_case(selector, meta["cargo_exit"], raw.decode("utf-8"))
                child["stage"] = "validation_budget"
                check_guard(validation_deadline, health)
                child["stage"] = "generated_extraction"
                child["generated_sha256"] = generated_identity(target, validation_deadline, health)
                child["stage"] = "source_after"
                require(source_identity(repo, runner, args.runner_sha256,
                                        validation_deadline, health) == receipt["source_before"],
                        "source_changed_after_child")
                require(health(), "health_guard_failed")
                child.update(status="validated", stage="complete")
            except GateError as exc:
                child.update(status="unverified", reason=str(exc))
            except (OSError, subprocess.SubprocessError, UnicodeError, ValueError, KeyError, IndexError):
                child.update(status="unverified", reason="child_guard_or_execution_error")
            record()
            # A quiescent, fully captured result with only a strict parser
            # mismatch is independently unverified; unaffected children may
            # continue. Any unknown process/EOF/resource/source/extraction
            # state must stop this group before another subprocess.
            if child["status"] != "validated":
                safe_parser_failure = (child["stage"] == "parse" and health()
                                       and child.get("output_complete") is True
                                       and child.get("process_reaped") is True
                                       and child.get("group_gone") is True
                                       and child.get("capture_reason") is None
                                       and child.get("timed_out") is False)
                if not safe_parser_failure:
                    for remaining_child in receipt["children"]:
                        if remaining_child["status"] == "not_run":
                            remaining_child["reason"] = "group_aborted_uncertain_guard"
                    raise GateError("group_aborted_uncertain_guard")
        receipt["stage"] = "resource_guard_postflight"
        require(health(), "health_guard_failed")
        require(postflight_deadline - time.monotonic() >=
                SOURCE_GUARD_SECONDS + 5 * TOOL_PROBE_SECONDS + TOOL_HASH_SECONDS + GENERATED_GUARD_SECONDS,
                "insufficient_full_postflight_budget")
        receipt["stage"] = "source_postflight"
        receipt["source_after"] = source_identity(repo, runner, args.runner_sha256, postflight_deadline, health)
        receipt["stage"] = "tool_postflight"
        _, _, receipt["tools_after"] = tool_identity(env, repo / REL, receipt["tool_probes_after"], postflight_deadline, health)
        receipt["stage"] = "generated_postflight"
        receipt["generated_sha256"] = generated_identity(target, postflight_deadline, health)
        receipt["stage"] = "group_acceptance"
        require(receipt["source_before"] == receipt["source_after"]
                and receipt["tools_before"] == receipt["tools_after"],
                "identity_changed_during_group")
        require(time.monotonic() < postflight_deadline, "live_deadline_exceeded")
        require(all(c["status"] == "validated" for c in receipt["children"]),
                "group_incomplete")
        require(health(), "health_guard_failed")
        receipt.update(status="validated_group_only", stage="complete")
    except GateError as exc:
        receipt.update(status="unverified", reason=str(exc))
    except (OSError, subprocess.SubprocessError, UnicodeError, ValueError, KeyError, IndexError):
        receipt.update(status="unverified", reason="group_guard_or_execution_error")
    finally:
        receipt["elapsed_from_job_start_seconds"] = round(time.time() - args.job_started_epoch, 3)
        record()
    return 0 if receipt["status"] == "validated_group_only" else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--target", type=Path, required=True)
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument("--group", choices=("positive", "negative"), required=True)
    parser.add_argument("--runner-sha256", required=True)
    parser.add_argument("--job-started-epoch", type=int, required=True)
    parser.add_argument("--guard-latch", type=Path, required=True)
    parser.add_argument("--guard-heartbeat", type=Path, required=True)
    return run(parser.parse_args())


if __name__ == "__main__":
    raise SystemExit(main())
