#!/usr/bin/env python3
"""Capture LLVM pass reports from a separate release build of a generated guest."""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


REPORT_DIR = "_IGATA_LLVM_DIAGNOSTICS_DIR"
PASS_REPORT = re.compile(rb"^\s*Pass execution timing report\s*$")
REPORT_TOTAL = re.compile(rb"^\s*Total Execution Time: [0-9]+(?:\.[0-9]+)? seconds\b")


def wrap_rustc(command, reports):
    args = command[1:]
    emits = "--emit" in args or any(arg.startswith("--emit=") for arg in args)
    if not emits:
        os.execvp(command[0], command)

    with tempfile.NamedTemporaryFile(dir=reports, prefix="rustc-", suffix=".stderr",
                                     delete=False) as stderr:
        result = subprocess.run([*command, "-C", "llvm-args=-time-passes"], stderr=stderr)
        stderr.seek(0)
        shutil.copyfileobj(stderr, sys.stderr.buffer)
        sys.stderr.buffer.flush()
    return result.returncode


def has_pass_report(path):
    found_heading = False
    with path.open("rb") as stream:
        for line in stream:
            if PASS_REPORT.match(line):
                found_heading = True
            elif found_heading and REPORT_TOTAL.match(line):
                return True
    return False


def diagnose(args):
    if len(args) != 2:
        sys.exit("usage: scripts/llvm-pass-diagnostics.py MANIFEST REPORT_DIR")
    manifest = Path(args[0]).resolve()
    if not manifest.is_file():
        sys.exit("expected an existing guest manifest")
    reports = Path(args[1]).resolve()
    try:
        reports.mkdir(mode=0o700)
    except OSError:
        sys.exit("expected a new report directory with an existing parent")
    env = os.environ.copy()
    env.update({
        REPORT_DIR: str(reports),
        "RUSTC_WRAPPER": str(Path(__file__).resolve()),
        "CARGO_INCREMENTAL": "0",
    })
    try:
        with tempfile.TemporaryDirectory(prefix="igata-llvm-target-") as target:
            with (reports / "cargo.log").open("wb") as log:
                result = subprocess.run(
                    ["cargo", "build", "--offline", "--release", "-j1",
                     "--manifest-path", manifest, "--target-dir", target],
                    env=env, stdout=log, stderr=subprocess.STDOUT,
                )
    except OSError:
        sys.exit("could not run the diagnostic build")
    if result.returncode:
        sys.exit("diagnostic build failed; see cargo.log in the private report directory")
    invocations = sum(has_pass_report(path) for path in reports.glob("rustc-*.stderr"))
    if not invocations:
        sys.exit("LLVM pass timing report missing or empty")
    print(json.dumps({"rustc_invocations_with_llvm_pass_reports": invocations}))
    return 0


if __name__ == "__main__":
    report_dir = os.environ.get(REPORT_DIR)
    if report_dir is not None:
        sys.exit(wrap_rustc(sys.argv[1:], report_dir))
    sys.exit(diagnose(sys.argv[1:]))
