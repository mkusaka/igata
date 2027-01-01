#!/usr/bin/env python3
"""Prospective outer monitor for the new wide-integer proof scope only.

Starts before either checkout. No tool acquisition or verifier invocation.
The anchor matches the pinned public generic Guard.observe() field inventory.
A missing/stale monitor or permanent failure latch is never healthy.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import time

GIB = 1024 * 1024 * 1024
MIN_FREE = 10 * GIB
MIN_RAM = 4 * GIB
MAX_GROWTH = 3 * GIB
LIVE_NS = 17 * 60 * 1_000_000_000
MAX_GAP_NS = 3_000_000_000
START_GAP_NS = 5_000_000_000
POLL_SECONDS = 0.4
OOM_KEYS = ("cgroup_oom", "cgroup_oom_kill", "system_oom_kill",
            "oom_cgroup_dev", "oom_cgroup_inode")
REASONS = {
    "bad_start_anchor", "path_identity", "device_changed", "metric_read",
    "duplicate_metric", "missing_metric", "bad_metric", "cgroup_identity",
    "cgroup_path", "disk_floor", "disk_growth", "memory_floor",
    "oom_changed", "sampling_gap", "live_deadline", "unexpected_control",
    "external_latch", "monitor_failure", "monitor_not_finished",
}


class Refused(RuntimeError):
    pass


def require(ok, reason):
    if not ok:
        raise Refused(reason)


def read_text(path, cap=65536):
    with path.open("rb") as stream:
        data = stream.read(cap + 1)
    require(0 < len(data) <= cap, "metric_read")
    return data.decode("ascii")


def selected(path, wanted):
    result = {}
    for line in read_text(path).splitlines():
        columns = line.split()
        if columns and columns[0] in wanted:
            require(columns[0] not in result, "duplicate_metric")
            require(len(columns) == 2 and columns[1].isdigit(), "bad_metric")
            result[columns[0]] = int(columns[1])
    require(set(result) == set(wanted), "missing_metric")
    return result


def mem_available():
    rows = [line for line in read_text(Path("/proc/meminfo")).splitlines()
            if line.startswith("MemAvailable:")]
    require(len(rows) == 1, "missing_metric")
    match = re.fullmatch(r"MemAvailable:\s+([0-9]+)\s+kB", rows[0])
    require(match is not None, "bad_metric")
    return int(match.group(1)) * 1024


def cgroup_path():
    proc = Path("/proc/self/cgroup")
    rows = [line[3:] for line in read_text(proc).splitlines() if line.startswith("0::")]
    require(len(rows) == 1 and rows[0].startswith("/")
            and ".." not in Path(rows[0]).parts, "cgroup_path")
    root = Path("/sys/fs/cgroup").resolve(strict=True)
    leaf = (root / rows[0].lstrip("/")).resolve(strict=True)
    require(leaf.is_relative_to(root) and leaf.is_dir(), "cgroup_path")
    return rows[0], root, leaf


def cgroup_observation():
    before, root, leaf = cgroup_path()
    identity = leaf.stat()
    headrooms = []
    for ancestor in (leaf, *leaf.parents):
        if not ancestor.is_relative_to(root):
            break
        limit_path = ancestor / "memory.max"
        used_path = ancestor / "memory.current"
        if ancestor == root and not limit_path.exists() and not used_path.exists():
            continue
        limit = read_text(limit_path).strip()
        used = read_text(used_path).strip()
        require(used.isdecimal() and (limit == "max" or limit.isdecimal()), "bad_metric")
        if limit != "max":
            headrooms.append(max(0, int(limit) - int(used)))
    local = selected(leaf / "memory.events", ("oom", "oom_kill"))
    system = selected(Path("/proc/vmstat"), ("oom_kill",))
    after, after_root, after_leaf = cgroup_path()
    later = leaf.stat()
    require((before, root, leaf) == (after, after_root, after_leaf)
            and (identity.st_dev, identity.st_ino) == (later.st_dev, later.st_ino),
            "cgroup_identity")
    return {
        "headroom": min(headrooms) if headrooms else None,
        "cgroup_oom": local["oom"],
        "cgroup_oom_kill": local["oom_kill"],
        "system_oom_kill": system["oom_kill"],
        "oom_cgroup_dev": identity.st_dev,
        "oom_cgroup_inode": identity.st_ino,
    }


def exact_directory(path):
    require(path.is_absolute() and path.resolve(strict=True) == path
            and path.is_dir() and not path.is_symlink(), "path_identity")
    return path


def observe(paths, device):
    require(all(path.is_dir() and not path.is_symlink()
                and path.stat().st_dev == device for path in paths), "device_changed")
    disk = shutil.disk_usage(paths[0])
    obs = {"free": disk.free, "used": disk.used, "ram": mem_available(),
           **cgroup_observation()}
    require(all(type(obs[k]) is int and obs[k] >= 0
                for k in ("free", "used", "ram", *OOM_KEYS))
            and (obs["headroom"] is None or
                 type(obs["headroom"]) is int and obs["headroom"] >= 0), "bad_metric")
    return obs


def oom(obs):
    return {key: obs[key] for key in OOM_KEYS}


def canonical(value):
    return (json.dumps(value, sort_keys=True, ensure_ascii=True, allow_nan=False,
                       separators=(",", ":")) + "\n").encode("ascii")


def publish(path, payload, sync=False, replace=False):
    require(0 < len(payload) <= 4096, "unexpected_control")
    temporary = path.with_name(path.name + ".new")
    require(not temporary.exists() and not temporary.is_symlink(), "unexpected_control")
    if not replace:
        require(not path.exists() and not path.is_symlink(), "unexpected_control")
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "wb") as stream:
        stream.write(payload)
        stream.flush()
        if sync:
            os.fsync(stream.fileno())
    temporary.replace(path)
    if sync:
        with path.open("rb") as stream:
            require(stream.read(4097) == payload, "unexpected_control")
        dfd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            os.fsync(dfd)
        finally:
            os.close(dfd)


def run(args):
    # All paths are controlled by the reviewed outer workflow, not by a
    # user input or a temp directory chosen by the verifier.
    ctrl = exact_directory(args.control)
    workspace = exact_directory(args.workspace)
    temp = Path("/tmp").resolve(strict=True)
    paths = (ctrl, workspace, temp)
    device = ctrl.stat().st_dev
    latch = ctrl / "failed"
    heartbeat = ctrl / "heartbeat"
    finish = ctrl / "finish"
    anchor_path = ctrl / "outer-anchor.json"
    receipt_path = ctrl / "guard-final.json"
    start_ns = args.start_ns
    initial = None
    anchor_sha = None
    samples = 0
    last_ns = start_ns
    peak_growth = 0
    max_gap = 0
    minimum_free = None
    minimum_ram = None
    minimum_headroom = None
    final_oom = None
    reason = None
    finished = False
    try:
        require(type(start_ns) is int and 0 <= time.monotonic_ns() - start_ns <= START_GAP_NS,
                "bad_start_anchor")
        require(not any(p.exists() or p.is_symlink()
                        for p in (latch, heartbeat, finish, anchor_path, receipt_path)),
                "unexpected_control")
        # Baseline is established before either checkout starts. All writes
        # (including any fallback to /tmp) must remain on this exact device.
        initial = observe(paths, device)
        require(initial["free"] >= MIN_FREE, "disk_floor")
        require(initial["ram"] >= MIN_RAM and (initial["headroom"] is None
                or initial["headroom"] >= MIN_RAM), "memory_floor")
        minimum_free = initial["free"]
        minimum_ram = initial["ram"]
        minimum_headroom = initial["headroom"]
        anchor = {"kind": "wide-integer-outer-v1", "start_ns": start_ns,
                  "device": device, "initial": initial}
        payload = canonical(anchor)
        anchor_sha = hashlib.sha256(payload).hexdigest()
        publish(anchor_path, payload, sync=True)
        last_ns = time.monotonic_ns()
        require(last_ns - start_ns <= START_GAP_NS, "bad_start_anchor")
        while True:
            require(not latch.exists() and not latch.is_symlink(), "external_latch")
            current = observe(paths, device)
            now = time.monotonic_ns()
            gap = now - last_ns
            max_gap = max(max_gap, gap)
            require(0 <= gap <= MAX_GAP_NS, "sampling_gap")
            require(0 <= now - start_ns < LIVE_NS, "live_deadline")
            final_oom = oom(current)
            require(final_oom == oom(initial), "oom_changed")
            require(current["free"] >= MIN_FREE, "disk_floor")
            growth = max(0, current["used"] - initial["used"], initial["free"] - current["free"])
            peak_growth = max(peak_growth, growth)
            require(peak_growth <= MAX_GROWTH, "disk_growth")
            require(current["ram"] >= MIN_RAM and (current["headroom"] is None
                    or current["headroom"] >= MIN_RAM), "memory_floor")
            minimum_free = current["free"] if minimum_free is None else min(minimum_free, current["free"])
            minimum_ram = current["ram"] if minimum_ram is None else min(minimum_ram, current["ram"])
            if current["headroom"] is not None:
                minimum_headroom = (current["headroom"] if minimum_headroom is None
                                    else min(minimum_headroom, current["headroom"]))
            samples += 1
            last_ns = now
            publish(heartbeat, (str(now) + "\n").encode("ascii"), replace=True)
            if finish.exists() or finish.is_symlink():
                require(finish.is_file() and not finish.is_symlink(), "unexpected_control")
                require(samples > 1, "monitor_not_finished")
                require(time.monotonic_ns() - last_ns <= MAX_GAP_NS, "sampling_gap")
                require(time.monotonic_ns() - start_ns < LIVE_NS, "live_deadline")
                finished = True
                break
            time.sleep(POLL_SECONDS)
    except Exception as exc:
        # No exception, source path, or kernel text leaves the monitor.
        code = str(exc) if isinstance(exc, Refused) else "monitor_failure"
        reason = code if code in REASONS else "monitor_failure"
    finally:
        if reason is not None or not finished:
            reason = reason or "monitor_not_finished"
            if not latch.exists() and not latch.is_symlink():
                try:
                    publish(latch, (reason + "\n").encode("ascii"), sync=True)
                except Exception:
                    pass
        try:
            receipt = {"kind": "wide-integer-monitor-v1",
                       "ok": finished and reason is None, "reason": reason,
                       "anchor_sha256": anchor_sha, "start_ns": start_ns, "device": device,
                       "samples": samples, "elapsed_ns": time.monotonic_ns() - start_ns,
                       "max_sample_gap_ns": max_gap, "minimum_free": minimum_free,
                       "minimum_ram": minimum_ram, "minimum_headroom": minimum_headroom,
                       "peak_growth": peak_growth, "oom_initial": oom(initial) if initial else None,
                       "oom_final": final_oom}
            if receipt["ok"] and not 0 < receipt["elapsed_ns"] < LIVE_NS:
                receipt["ok"] = False
                receipt["reason"] = "live_deadline"
                if not latch.exists() and not latch.is_symlink():
                    publish(latch, b"live_deadline\n", sync=True)
            publish(receipt_path, canonical(receipt), sync=True)
            if receipt["ok"] and time.monotonic_ns() - start_ns >= LIVE_NS:
                # The file may exist, but an over-cap publication is not
                # evidence: the wrapper receives nonzero and latch persists.
                if not latch.exists() and not latch.is_symlink():
                    publish(latch, b"live_deadline\n", sync=True)
                return 1
            return 0 if receipt["ok"] and receipt["reason"] is None else 1
        except Exception:
            # A missing/invalid final receipt cannot become evidence.
            return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--workspace", type=Path, required=True)
    parser.add_argument("--start-ns", type=int, required=True)
    args = parser.parse_args()
    try:
        return run(args)
    except Exception:
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
