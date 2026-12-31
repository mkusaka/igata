#!/usr/bin/env python3
"""Paired generation-only default-worker experiment; never mutates checkouts."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile

NAMES = ("mpy", "qjs", "graphviz", "sqlite3", "lua")
SCOPES = ("full-module", "entry-filtered")
MIN_FREE = 4 * 1024**3


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def free(path):
    n = shutil.disk_usage(path).free
    if n <= MIN_FREE:
        raise RuntimeError(f"disk safety boundary: {n} <= {MIN_FREE}")
    return n


def output_json(path, obj):
    with path.open("x") as f:
        print(json.dumps(obj, indent=2, sort_keys=True), file=f)


def load_rows(path):
    return [json.loads(line) for line in path.read_text().splitlines()]


def tree_receipt(root):
    entries = []
    digest = hashlib.sha256()
    total = 0
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            raise RuntimeError(f"Unexpected symlink {path}")
        if path.is_file():
            name = path.relative_to(root).as_posix()
            file_hash = sha(path)
            size = path.stat().st_size
            total += size
            digest.update(name.encode() + b"\0" + file_hash.encode() + b"\n")
            entries.append((name, size, file_hash))
        elif not path.is_dir():
            raise RuntimeError(f"Unexpected output {path}")
    if not entries:
        raise RuntimeError("Empty output tree")
    return {"sha256": digest.hexdigest(), "files": len(entries), "bytes": total, "entries": entries}


def check_inputs(inputs, expected):
    for name in NAMES:
        row = expected[name, "full-module"]
        path = inputs / (name + ".wasm")
        if sha(path) != row["input_wasm_sha256"] or path.stat().st_size != row["input_wasm_bytes"]:
            raise RuntimeError(f"Unexpected pinned input: {name}")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--source", type=Path, required=True)
    p.add_argument("--old", type=Path, required=True)
    p.add_argument("--new", type=Path, required=True)
    p.add_argument("--inputs", type=Path, required=True)
    p.add_argument("--baseline-receipt", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--tmp", type=Path, required=True)
    args = p.parse_args()
    source = args.source.resolve()
    inputs = args.inputs.resolve()
    tmp = args.tmp.resolve()
    out = args.out.resolve()
    binaries = {"baseline": args.old.resolve(), "adaptive": args.new.resolve()}
    expected = {(r["workload"], r["scope"]): r for r in load_rows(args.baseline_receipt)}
    assert set(expected) == {(n, s) for n in NAMES for s in SCOPES}
    check_inputs(inputs, expected)
    out.mkdir(exist_ok=False)
    commit = subprocess.check_output(["git", "-C", source, "rev-parse", "HEAD"], text=True).strip()
    if subprocess.check_output(["git", "-C", source, "status", "--porcelain"], text=True).strip():
        raise RuntimeError("candidate checkout is not clean")
    output_json(out / "metadata.json", {
        "candidate_commit": commit,
        "compiler_sha256": {k: sha(v) for k,v in binaries.items()},
        "os": platform.system(), "release": platform.release(),
        "arch": platform.machine(), "affinity_cpu_count": len(os.sched_getaffinity(0)),
        "cpu_count_api": os.cpu_count(), "disk_free_at_start": free(tmp),
        "release_profile": "locked offline, thin LTO, codegen-units=1",
        "scope_and_compiler_orders": "alternating; round 1 baseline then adaptive, filtered first",
        "measurement": "generation only, fresh output, same pinned compiler args",
        "baseline_input_receipt_sha256": sha(args.baseline_receipt),
    })
    rows = []
    # Timed suite. Scope and compiler order alternate; both compilers within
    # each round use identical argument order and same pinned Wasm.
    for r in range(1, 6):
        scope_order = "filtered-first" if r % 2 else "full-first"
        compiler_order = ("baseline","adaptive") if r % 2 else ("adaptive","baseline")
        for compiler in compiler_order:
            run = out / f"round-{r}" / compiler
            run.mkdir(parents=True)
            env = {**os.environ, "IGATA_WORKLOAD_GENERATION":"paired",
                   "IGATA_WORKLOAD_GENERATION_ORDER":scope_order,
                   "IGATA_BIN":str(binaries[compiler]), "IGATA_WORKLOAD_DIR":str(inputs),
                   "TMPDIR":str(tmp)}
            before = free(tmp)
            with (run / "pairs.jsonl").open("x") as stdout, (run / "stderr.txt").open("x") as stderr:
                subprocess.run(["bash", "scripts/workloads.sh", "large"], cwd=source,
                               env=env, stdout=stdout, stderr=stderr, check=True)
            subprocess.run(["node", "scripts/workloads/check-generation.cjs", run / "pairs.jsonl", run],
                           cwd=source, check=True)
            here = load_rows(run / "pairs.jsonl")
            assert len(here) == 10
            for row in here:
                known = expected[row["workload"],row["scope"]]
                assert all(known[k] == row[k] for k in
                           ("input_wasm_sha256","input_wasm_bytes","compile_args","generated_rs_bytes"))
                rows.append({**row, "round":r, "compiler":compiler,
                             "scope_order":scope_order, "compiler_order":list(compiler_order)})
            output_json(run / "run.json", {"free_before_bytes":before,"free_after_bytes":free(tmp)})
    with (out / "all.jsonl").open("x") as f:
        for row in rows:
            print(json.dumps(row, sort_keys=True), file=f)
    assert len(rows) == 100
    # Non-timed output equivalence for all ten default combinations, plus
    # explicit 1/4/9 on Lua (both full and filtered). Temporary output only,
    # never remove prior worktrees/caches.
    with (out/"tree-receipts.jsonl").open("x") as f:
        for n in NAMES:
            for scope in SCOPES:
                for jobs in (None,1,4,9) if n == "lua" else (None,):
                    recs = {}
                    for compiler, binary in binaries.items():
                        free(tmp)
                        with tempfile.TemporaryDirectory(prefix="adaptive-tree-", dir=tmp) as d:
                            guest = Path(d) / "guest"
                            extra = [] if jobs is None else ["--jobs",str(jobs)]
                            command = [binary, "compile", inputs/(n+".wasm"), "-o",guest,
                                       *expected[n,scope]["compile_args"],*extra]
                            subprocess.run(command,check=True)
                            recs[compiler] = tree_receipt(guest)
                    same = recs["baseline"] == recs["adaptive"]
                    # Full per-file entries kept in memory only; digest
                    # covers sorted names and file content.
                    result = {"workload":n,"scope":scope,"explicit_jobs":jobs,
                              "equal":same,
                              **{k:{a:b for a,b in v.items() if a!="entries"} for k,v in recs.items()}}
                    print(json.dumps(result, sort_keys=True),file=f,flush=True)
                    if not same:
                        raise RuntimeError(f"output tree differs: {n}/{scope}/{jobs}")
    index = {(r["compiler"],r["round"],r["workload"],r["scope"]):r for r in rows}
    stats = []
    for n in NAMES:
        for scope in SCOPES:
            old = [index["baseline",i,n,scope]["generate"] for i in range(1,6)]
            new = [index["adaptive",i,n,scope]["generate"] for i in range(1,6)]
            def dist(values):
                return {"min":min(values), "median":statistics.median(values), "max":max(values)}
            stats.append({"workload":n, "scope":scope,
                **{compiler:{k:dist([g[k] for g in series]) for k in
                             ("ms","wasm_mb_per_s","peak_rss_per_wasm_byte")}
                   for compiler,series in (("baseline",old),("adaptive",new))},
                "paired_time_ratio":dist([b["ms"]/a["ms"] for a,b in zip(old,new)]),
                "paired_rss_ratio":dist([b["peak_kib"]/a["peak_kib"] for a,b in zip(old,new)])})
    output_json(out/"summary.json",stats)
    print(f"100 timing rows, 16 output comparison receipts, free={free(tmp)}")

if __name__ == "__main__":
    main()
