#!/usr/bin/env python3
"""Sample hard Hosted resource limits. Run before checkout and through final receipt."""
import argparse
import json
import os
from pathlib import Path
import re
import time

GiB = 1024 ** 3
GROWTH_MAX = 3 * GiB
AVAILABLE_DISK = 10 * GiB
AVAILABLE_RAM = 4 * GiB
LIVE = 1020

def check(ok, code):
    if not ok:
        raise RuntimeError(code)

def read(path, limit=65536):
    with open(path, "rb") as f:
        raw = f.read(limit + 1)
    check(0 < len(raw) <= limit, "unbounded_metric")
    return raw.decode("ascii")

def kv(raw, sep=None):
    rows = {}
    for line in raw.splitlines():
        if sep:
            key, value = line.split(sep, 1)
        else:
            key, value = line.split(None, 1)
        check(key not in rows, "duplicate_metric")
        rows[key] = value.strip()
    return rows

def cg_paths():
    lines = read("/proc/self/cgroup").splitlines()
    loc = [v[3:] for v in lines if v.startswith("0::")]
    check(len(loc) == 1 and loc[0].startswith("/") and ".." not in Path(loc[0]).parts, "unsupported_cgroup_path")
    # Unified cgroup v2 mount. Map the process path relative to the
    # mount's own root (possibly a namespace root), never guess a leaf.
    mount = []
    for line in read("/proc/self/mountinfo", 1024 * 1024).splitlines():
        left, _, right = line.partition(" - ")
        if right.split()[:1] == ["cgroup2"]:
            fs = left.split()
            if len(fs) >= 5 and fs[4] == "/sys/fs/cgroup":
                mount.append((Path(fs[3]), Path(fs[4])))
    check(len(mount) == 1, "missing_cgroup_v2_mount")
    root, mountpoint = mount[0]
    pos = Path(loc[0])
    if pos.is_relative_to(root):
        leaf = mountpoint / pos.relative_to(root)
    elif pos == Path("/"):
        leaf = mountpoint
    else:
        raise RuntimeError("unmapped_cgroup_leaf")
    check(leaf.is_dir() and not leaf.is_symlink(), "missing_cgroup_leaf")
    paths = []
    while True:
        paths.append(leaf)
        if leaf == mountpoint:
            break
        leaf = leaf.parent
    return paths

def resource(cgs, fs_paths):
    disk = {}
    for path in fs_paths:
        st = os.statvfs(path)
        device = str(os.stat(path).st_dev)
        available = st.f_bavail * st.f_frsize
        disk[device] = min(disk.get(device, available), available)
    mem_s = kv(read("/proc/meminfo"), ":")["MemAvailable"]
    check(bool(re.fullmatch(r"\d+ kB", mem_s)), "bad_available_memory")
    ram = int(mem_s.split()[0]) * 1024
    kernel = kv(read("/proc/vmstat"))["oom_kill"]
    check(kernel.isdecimal(), "bad_system_oom")
    oom = {"kernel": int(kernel)}
    seen = 0
    for idx, path in enumerate(cgs):
        # The true cgroup v2 root has no controller files on some hosts.
        # Only skip that root; an unobservable delegated leaf is unsupported.
        if idx == len(cgs)-1 and len(cgs) > 1 and not (path / "memory.events").exists():
            continue
        event = kv(read(path / "memory.events"))
        check({"oom", "oom_kill"} <= set(event), "missing_cgroup_oom")
        for key in ("oom", "oom_kill", "oom_group_kill"):
            if key in event:
                check(event[key].isdecimal(), "bad_cgroup_oom")
                oom[f"{idx}:{key}"] = int(event[key])
        current = read(path / "memory.current").strip()
        limit = read(path / "memory.max").strip()
        check(current.isdecimal() and (limit == "max" or limit.isdecimal()), "bad_cgroup_memory")
        if limit != "max":
            ram = min(ram, int(limit)-int(current))
        seen += 1
    check(seen >= 1, "no_observable_memory_cgroup")
    return disk, ram, oom

def publish(path, content):
    temp = path.with_suffix(".new")
    with temp.open("x", encoding="ascii") as f:
        f.write(content)
    temp.replace(path)

def main():
    a = argparse.ArgumentParser()
    a.add_argument("control", type=Path)
    a.add_argument("workspace", type=Path)
    a.add_argument("epoch", type=int)
    args = a.parse_args()
    control = args.control.resolve(strict=True)
    workspace = args.workspace.resolve(strict=True)
    latch = control / "failed"
    done = control / "guard-final.json"
    start_epoch = args.epoch
    elapsed = time.time() - start_epoch
    check(0 <= elapsed <= 15, "invalid_initial_anchor")
    anchor = time.monotonic() - elapsed
    low_disk = low_ram = None
    peak = samples = 0
    last = time.monotonic()
    err = None
    finished = False
    try:
        cgs = cg_paths()
        paths = [control, workspace, Path("/tmp").resolve(strict=True)]
        baseline, _, first_oom = resource(cgs, paths)
        publish(control / "start-epoch", f"{start_epoch}\n")
        while True:
            now = time.monotonic()
            check(now-anchor < LIVE and now-last <= 3.0, "guard_time_or_sampling_gap")
            disk, ram, oom = resource(cgs, paths)
            check(set(disk) == set(baseline), "filesystem_changed")
            growth = sum(max(0, baseline[k]-v) for k,v in disk.items())
            available = min(disk.values())
            check(oom == first_oom, "oom_changed")
            check(available >= AVAILABLE_DISK, "disk_floor")
            check(growth <= GROWTH_MAX, "disk_growth")
            check(ram >= AVAILABLE_RAM, "memory_floor")
            low_disk = available if low_disk is None else min(low_disk, available)
            low_ram = ram if low_ram is None else min(low_ram, ram)
            peak = max(peak, growth)
            last = now
            samples += 1
            publish(control / "heartbeat", f"{now:.6f}\n")
            if (control / "finish").is_file():
                finished = True
                break
            time.sleep(0.4)
    except (OSError, UnicodeError, ValueError, KeyError, IndexError, RuntimeError) as exc:
        bounded = str(exc) if isinstance(exc, RuntimeError) else "guard_metric_error"
        err = bounded if re.fullmatch(r"[a-z_]{1,48}", bounded) else "guard_error"
        if not latch.exists():
            publish(latch, err + "\n")
    finally:
        if not finished and err is None:
            err = "monitor_did_not_finish"
            if not latch.exists():
                publish(latch, err + "\n")
        publish(done, json.dumps({"ok": finished and err is None, "reason": err, "samples": samples,
                                  "peak_filesystem_growth_bytes": peak,
                                  "minimum_disk_available_bytes": low_disk,
                                  "minimum_ram_available_bytes": low_ram,
                                  "elapsed_seconds": round(time.monotonic()-anchor, 3)},
                                 sort_keys=True) + "\n")
    return 0 if finished and err is None else 1

if __name__ == "__main__":
    raise SystemExit(main())
