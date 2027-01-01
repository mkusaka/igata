#!/usr/bin/env python3
"""Stage the exact isolated Reply crate and run one bounded Hosted group."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tarfile
import time
import tomllib
from types import SimpleNamespace

REL = Path("verification/loom-reply")
MOLD_URL = "https://github.com/rui314/mold/releases/download/v3.1.0/mold-3.1.0-x86_64-linux.tar.gz"
MOLD_ARCHIVE = "9254744b9abdc64614d3a1fdd9b651344f5e41d2519e1a17dc41ff65a37bd76d"
MOLD_LENGTH = 8976953
MOLD_MEMBER = "mold-3.1.0-x86_64-linux/bin/mold"
RUST = "1.101.0-x86_64-unknown-linux-gnu"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"

class Refusal(Exception):
    pass

def require(test, stage):
    if not test:
        raise Refusal(stage)

def normalize(data):
    return json.dumps(data, sort_keys=True, separators=(",", ":"), ensure_ascii=True, allow_nan=False)

def hash_file(path, cap, health):
    require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size <= cap, "file_outside_scope")
    total = 0
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for part in iter(lambda: f.read(262144), b""):
            total += len(part)
            require(total <= cap and health(), "hash_budget")
            digest.update(part)
    return digest.hexdigest()

def extract_mold(archive, directory, binary_hash, health):
    require(archive.stat().st_size == MOLD_LENGTH and hash_file(archive, MOLD_LENGTH, health) == MOLD_ARCHIVE,
            "archive_pin")
    selected = 0
    count = total = 0
    out = directory / "mold"
    # Never extract a path, link or script from the archive. Copy only the
    # bytes of the single expected, regular executable into a fresh file.
    with tarfile.open(archive, "r|gz") as tf:
        for item in tf:
            count += 1
            total += item.size
            require(count <= 1024 and 0 <= item.size <= 64*1024**2
                    and total <= 256*1024**2 and health(), "archive_bounds")
            if item.name != MOLD_MEMBER:
                continue
            selected += 1
            require(selected == 1 and item.isfile() and item.size > 0, "archive_member")
            stream = tf.extractfile(item)
            require(stream is not None, "archive_reader")
            n = 0
            with stream, out.open("xb") as f:
                for part in iter(lambda: stream.read(262144), b""):
                    n += len(part)
                    require(n <= item.size and health(), "archive_stream")
                    f.write(part)
            require(n == item.size, "archive_size")
    require(selected == 1 and hash_file(out, 64*1024**2, health) == binary_hash, "mold_binary_pin")
    out.chmod(0o755)
    os.link(out, directory / "ld.mold")

def check_parents(crate):
    for path in [crate, *crate.parents]:
        for name in ("config", "config.toml"):
            p = path / ".cargo" / name
            require(not p.exists() and not p.is_symlink(), "ambient_cargo_config")

def failure_diagnostics(path, group, deadline):
    # Failure reporting only, inside the existing reporting window. Never
    # launch a child, relay free text, change acceptance, or retry a case.
    stages = {"initial", "resource_guard_preflight", "parser_selfcheck", "source_preflight",
              "isolated_environment", "tool_preflight", "children", "resource_guard_postflight",
              "source_postflight", "tool_postflight", "generated_postflight", "group_acceptance",
              "full_budget", "resource_guard_before", "source_before", "cargo_test", "parse",
              "validation_budget", "generated_extraction", "source_after", "not_run", "unavailable",
              "resolve_rustc", "resolve_cargo", "rustc_version", "cargo_version", "mold_version"}
    allowed = ({"pa::", "pb::"} if group == "positive" else
               {"negative::lost_wake", "negative::wrong_value", "negative::stale_waker"})
    def emit(stage, selector=None, row=None):
        if time.monotonic() >= deadline:
            return
        row = row or {}
        exit_code = row.get("cargo_exit", row.get("exit"))
        size = row.get("output_bytes")
        sha = row.get("output_sha256")
        print(normalize({"stage": stage if isinstance(stage, str) and stage in stages else "unavailable",
                         "selector": selector if isinstance(selector, str) and selector in allowed else None,
                         "exit": exit_code if type(exit_code) is int and -255 <= exit_code <= 255 else None,
                         "bytes": size if type(size) is int and 0 <= size <= 262144 else None,
                         "sha256": sha if isinstance(sha, str) and re.fullmatch("[0-9a-f]{64}", sha) else None}))
    if time.monotonic() >= deadline:
        return
    if not path.is_file() or path.is_symlink() or not 0 < path.stat().st_size <= 49152:
        emit("unavailable")
        return
    with path.open("rb") as f:
        data = f.read(49153)
    if len(data) > 49152:
        emit("unavailable")
        return
    receipt = json.loads(data)
    if receipt.get("group") != group:
        emit("unavailable")
        return
    emit(receipt.get("stage"))
    for row in receipt.get("children", [])[:len(allowed)]:
        if row.get("status") != "validated":
            emit(row.get("stage", "not_run"), row.get("selector"), row)
    for key in ("tool_probes_before", "tool_probes_after"):
        for row in receipt.get(key, [])[:5]:
            if row.get("exit") != 0 or row.get("capture_reason") is not None:
                emit(row.get("stage"), row=row)

def run(a):
    checkout = a.checkout.resolve(strict=True)
    ctrl = a.control.resolve(strict=True)
    engine_path = checkout / REL / "run.py"
    def prehealth():
        return time.time() - a.epoch < 1020 and not (ctrl / "failed").exists()
    require(hash_file(engine_path, 65536, prehealth) == a.engine, "runner_pin")
    spec = importlib.util.spec_from_file_location("isolated_reply_runner", engine_path)
    engine = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(engine)
    deadline = time.monotonic() + a.epoch + 1020 - time.time()
    def healthy():
        return (time.monotonic() < deadline and
                engine.guard_healthy(ctrl / "failed", ctrl / "heartbeat"))
    require(healthy() and 0 <= time.time()-a.epoch < 1020, "setup_guard")
    work = ctrl / "work"
    work.mkdir()
    stage = work / "staged"
    crate = stage / REL
    crate.mkdir(parents=True)
    envhome = work / "home"
    rusthome = work / "rustup"
    cargohome = work / "cargo"
    bindir = work / "bin"
    temp = work / "tmp"
    for p in (envhome, rusthome, cargohome, bindir, temp):
        p.mkdir()
    for rel, expected in engine.PINS.items():
        source = checkout / rel
        require(hash_file(source, 65536, healthy) == expected, "source_pin")
        target = stage / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as f:
            f.write(source.read_bytes())
        require(hash_file(target, 65536, healthy) == expected, "staged_source_pin")
    check_parents(crate)
    # Use only the preinstalled standard rustup manager and system programs.
    manager = shutil.which("rustup")
    require(manager is not None, "no_rustup")
    manager = Path(manager).absolute()
    bindir_manager = (bindir / "rustup")
    os.symlink(manager.resolve(strict=True), bindir_manager)
    env = {"HOME": str(envhome), "RUSTUP_HOME": str(rusthome), "CARGO_HOME": str(cargohome),
           "RUSTUP_TOOLCHAIN": RUST, "PATH": f"{bindir}:/usr/bin:/bin",
           "TMPDIR": str(temp), "LANG": "C.UTF-8", "LC_ALL": "C.UTF-8",
           "CARGO_TERM_COLOR": "never", "CARGO_NET_RETRY": "0"}
    group_cases = 2 if a.group == 'positive' else 3
    # Full per-child 240s including cleanup, plus 3s source precheck + 5s validation per
    # child, 45s preflight, and 60s reporting/postflight. Never start
    # an expensive phase on the strength of an assumed short test.
    group_reserve = group_cases*(3+240+5) + 45 + 60
    setup_deadline = deadline - group_reserve
    observations = []
    def command(label, cmd, seconds, env_override=None):
        require(healthy() and setup_deadline-time.monotonic()  >= seconds, "setup_full_budget")
        meta, raw = engine.bounded_capture(cmd, crate, env_override or env, seconds, setup_deadline, healthy)
        # Fixed, bounded observations only; never print acquired content.
        record = {"stage": label, **meta}
        observations.append(record)
        temp_record = ctrl / "setup-observations.new"
        with temp_record.open("x", encoding="ascii") as f:
            f.write(normalize(observations)+"\n")
        temp_record.replace(ctrl / "setup-observations.json")
        if not engine.capture_ok(meta) or meta["exit"] != 0:
            print(normalize(record))
            raise Refusal(label)
        return raw

    command("rust_install", [str(bindir_manager), "toolchain", "install", RUST, "--profile", "minimal"], 120)
    # Only the exact checksummed public release; cap both transfer and output.
    bundle = work / "mold.tar.gz"
    command("mold_acquisition", ["/usr/bin/curl", "--fail", "--silent", "--show-error",
            "--location", "--proto", "=https", "--proto-redir", "=https", "--tlsv1.2",
            "--max-time", "50", "--max-filesize", str(MOLD_LENGTH),
            "--output", str(bundle), MOLD_URL], 55)
    extract_mold(bundle, bindir, engine.MOLD, healthy)
    cc = Path("/usr/bin/cc").resolve(strict=True)
    found = command("linker_lookup", [str(cc), "-print-prog-name=ld.mold"], 6).decode("ascii").strip()
    resolved = shutil.which(found, path=env["PATH"]) if found == "ld.mold" else found
    require(resolved is not None and Path(resolved).is_absolute()
            and Path(resolved).samefile(bindir / "ld.mold"), "wrong_active_ld_mold")
    cargo = rusthome / "toolchains" / RUST / "bin" / "cargo"
    rustc = cargo.parent / "rustc"
    require(cargo.is_file() and rustc.is_file(), "missing_installed_toolchain")
    env["PATH"] = f"{bindir}:{cargo.parent}:/usr/bin:/bin"
    env["RUSTC"] = str(rustc)
    packages = tomllib.loads((crate / "Cargo.lock").read_text())["package"]
    wanted = {p["name"]+"-"+p["version"]+".crate": p["checksum"]
              for p in packages if p.get("source") == REGISTRY}
    require(len(packages) == 27 and len(wanted) == 26, "registry_lock_shape")
    command("locked_fetch", [str(cargo), "fetch", "--locked", "--manifest-path", str(crate/"Cargo.toml")], 60)
    downloads = {}
    for f in (cargohome/"registry"/"cache").glob("*/*.crate"):
        require(f.name in wanted and f.name not in downloads, "extra_registry_crate")
        downloads[f.name] = hash_file(f, 48*1024**2, healthy)
    require(downloads == wanted, "registry_archive_checksums")
    setup = {"schema": "reply-setup-v1", "toolchain": RUST, "runner": a.engine,
             "mold_archive": MOLD_ARCHIVE, "mold_archive_bytes": MOLD_LENGTH,
             "mold_binary": engine.MOLD, "active_ld_mold": hash_file((bindir/"ld.mold").resolve(), 64*1024**2, healthy),
             "rustup": hash_file(manager.resolve(), 128*1024**2, healthy),
             "cc": hash_file(cc, 128*1024**2, healthy),
             "python": hash_file(Path(sys.executable).resolve(), 128*1024**2, healthy),
             "registry": downloads}
    with (ctrl/"setup.json").open("x", encoding="ascii") as f:
        f.write(normalize(setup)+"\n")
    require(healthy() and deadline-time.monotonic() >= group_reserve, "pre_run_guard")
    # Permit no ambient wrappers, flags, proxy settings, or network
    # overrides to leak into the offline compiler/test subprocesses.
    os.environ.clear()
    os.environ.update(env)
    rc = engine.run(SimpleNamespace(
        repo=stage, target=work/"target", group=a.group, runner_sha256=a.engine,
        receipt=ctrl/"group.json", job_started_epoch=a.epoch,
        guard_latch=ctrl/"failed", guard_heartbeat=ctrl/"heartbeat"))
    if rc != 0:
        try:
            failure_diagnostics(ctrl/"group.json", a.group, deadline)
        except (OSError, UnicodeError, ValueError, KeyError, TypeError, AttributeError):
            pass  # Diagnostics cannot change the original nonzero result.
    return rc

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkout", type=Path, required=True)
    parser.add_argument("--control", type=Path, required=True)
    parser.add_argument("--epoch", type=int, required=True)
    parser.add_argument("--engine", required=True)
    parser.add_argument("--group", choices=["positive", "negative"], required=True)
    a = parser.parse_args()
    try:
        return run(a)
    except (OSError, ValueError, KeyError, TypeError, UnicodeError, tarfile.TarError, Refusal) as exc:
        msg = str(exc) if isinstance(exc, Refusal) and re.fullmatch(r"[a-z_]+", str(exc)) else "setup_refused"
        print(f"Worker reply group stopped: {msg}. No verification credit.")
        return 1

if __name__ == "__main__":
    raise SystemExit(main())
