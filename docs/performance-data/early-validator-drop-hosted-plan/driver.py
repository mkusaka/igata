#!/usr/bin/env python3
"""Preregistered early validator release experiment: balanced A/A and A/B comparisons."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import random
import shutil
import statistics
import subprocess
import tempfile
import time

NAMES = ("mpy", "qjs", "graphviz", "sqlite3", "lua")
SCOPES = ("full-module", "entry-filtered")
KINDS = ("A/A", "A/B")
ROUNDS = 8
SEEDS = (20270112, 20270113)
MIN_FREE = 42 * 1024**3 // 10
BASE = "ce0b81a2f6467a3c430aecc81ee373fde58977922ced2380839e49d4b800b24d"
BASE_TREE = "6ecb54b5d82c80156caf04275ae1d789ea0c9bca54be804cd63ee753d29fb2cf"
CANDIDATE_TREE = "a680ca6fe731b68e5ef7e0caf4740f22fc045267aed05febd7296c96eb227993"
LOCK_SHA = "43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737"

def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def free(tmp):
    n = shutil.disk_usage(tmp).free
    if n <= MIN_FREE:
        raise RuntimeError(f"disk safety boundary: {n} <= {MIN_FREE}")
    return n

def json_file(p, value):
    with p.open("x") as f:
        print(json.dumps(value, indent=2, sort_keys=True), file=f)

def json_line(f, value):
    print(json.dumps(value, sort_keys=True), file=f, flush=True)

def dist(xs):
    return {"min":min(xs),"median":statistics.median(xs),"max":max(xs),"samples":xs}

def git_id(path, spec):
    return subprocess.check_output(["git","-C",path,"rev-parse",spec],text=True).strip()

def check_inputs(inputs, expected):
    for name in NAMES:
        path = inputs/(name+".wasm")
        row = expected[name,"full-module"]
        if sha(path)!=row["input_wasm_sha256"] or path.stat().st_size!=row["input_wasm_bytes"]:
            raise RuntimeError(f"unexpected fixture: {name}")

def tree_receipt(root):
    digest=hashlib.sha256();entries=[];total=0
    for path in sorted(root.rglob("*")):
        if path.is_symlink():
            raise RuntimeError("unexpected symlink")
        if path.is_file():
            name=path.relative_to(root).as_posix()
            h=sha(path);size=path.stat().st_size
            entries.append((name,size,h));total+=size
            digest.update(name.encode()+b"\0"+h.encode()+b"\n")
        elif not path.is_dir():
            raise RuntimeError("unexpected file type")
    assert entries
    return {"sha256":digest.hexdigest(),"files":len(entries),"bytes":total,"entries":entries}

def cpu_stat():
    # Optional environment-wide observation; not attribution to a compiler.
    p=Path("/sys/fs/cgroup/cpu.stat")
    try:
        return {k:int(v) for k,v in (line.split() for line in p.read_text().splitlines())
                if k in {"nr_periods","nr_throttled","throttled_usec"}}
    except (OSError,ValueError):
        return {}

def main():
    p=argparse.ArgumentParser()
    p.add_argument("--seed",type=int,choices=SEEDS,required=True)
    p.add_argument("--source",type=Path,required=True)
    p.add_argument("--baseline-rev",required=True)
    p.add_argument("--baseline-build-receipt",type=Path,required=True)
    p.add_argument("--candidate-build-receipt",type=Path,required=True)
    p.add_argument("--baseline",type=Path,required=True)
    p.add_argument("--candidate",type=Path,required=True)
    p.add_argument("--inputs",type=Path,required=True)
    p.add_argument("--receipt",type=Path,required=True)
    p.add_argument("--out",type=Path,required=True)
    p.add_argument("--tmp",type=Path,required=True)
    a=p.parse_args()
    source=a.source.resolve()
    inputs=a.inputs.resolve();tmp=a.tmp.resolve();out=a.out.resolve()
    bins={"A":a.baseline.resolve(),"B":a.candidate.resolve()}
    assert bins["A"]!=bins["B"] and sha(bins["A"])!=sha(bins["B"])
    expected={(r["workload"],r["scope"]):r for r in
              (json.loads(line) for line in a.receipt.read_text().splitlines())}
    assert set(expected)=={(n,s) for n in NAMES for s in SCOPES}
    if subprocess.check_output(["git","-C",source,"status","--porcelain"],text=True).strip():
        raise RuntimeError("unclean candidate source checkout")
    baseline_commit=git_id(source,a.baseline_rev)
    baseline_tree=git_id(source,a.baseline_rev+"^{tree}")
    assert baseline_commit == BASE and baseline_tree == BASE_TREE
    baseline_build_commit = BASE
    baseline_build_tree=git_id(source,baseline_build_commit+"^{tree}")
    identity_paths=["src","Cargo.toml","Cargo.lock",".cargo","LICENSE",
        "recipes/sqlite-memory","recipes/lua","recipes/zlib",
        "scripts/workloads.sh","scripts/workloads/generation-pair.sh",
        "scripts/workloads/generation-time.c","scripts/workloads/check-generation.cjs"]
    subprocess.run(["git","-C",source,"diff","--quiet",baseline_build_commit,
                    baseline_commit,"--",*identity_paths],check=True)
    candidate_commit=git_id(source,"HEAD")
    candidate_tree=git_id(source,"HEAD^{tree}")
    assert candidate_tree == CANDIDATE_TREE and git_id(source,"HEAD^") == BASE
    assert sha(source/"Cargo.lock") == LOCK_SHA
    receipts={k:json.loads(path.read_text()) for k,path in
              (("A",a.baseline_build_receipt),("B",a.candidate_build_receipt))}
    for k,commit,tree in (("A",baseline_build_commit,baseline_build_tree),("B",candidate_commit,candidate_tree)):
        r=receipts[k]
        assert r["commit"]==commit and r["tree"]==tree and r["binary_sha256"]==sha(bins[k])
        assert r["actual_root_compiled"] is True and r["exit"]==0 and r["source_lock_sha256"] == LOCK_SHA and r["fresh_target"] is True
    assert receipts["A"]["flags"]==receipts["B"]["flags"]
    delta=subprocess.check_output(["git","-C",source,"diff","--name-only",baseline_commit,candidate_commit],text=True).splitlines()
    assert set(delta)=={"src/lower.rs","tests/output.rs","tests/run.rs","tests/guests/entry-local-init.wat"}
    check_inputs(inputs,expected)
    out.mkdir(exist_ok=False)
    rng=random.Random(a.seed)
    orientation={}
    for kind in KINDS:
        for n in NAMES:
            for s in SCOPES:
                choices=[False]*(ROUNDS//2)+[True]*(ROUNDS//2)
                rng.shuffle(choices)
                orientation[kind,n,s]=choices
    schedule=[]
    for round_num in range(1,ROUNDS+1):
        blocks=[(k,n,s) for k in KINDS for n in NAMES for s in SCOPES]
        rng.shuffle(blocks)
        for kind,n,scope in blocks:
            arms=["A0","A1"] if kind=="A/A" else ["A","B"]
            if orientation[kind,n,scope][round_num-1]:
                arms.reverse()
            schedule.append({"round":round_num,"pair_kind":kind,"workload":n,"scope":scope,"order":arms})
    assert len(schedule)==160
    json_file(out/"schedule.json",schedule)
    timer_source=source/"scripts/workloads/generation-time.c"
    json_file(out/"metadata.json",{
        "comparison_base_commit":baseline_commit,"comparison_base_tree":baseline_tree,
        "baseline_build_commit":baseline_build_commit,"baseline_build_tree":baseline_build_tree,
        "baseline_reuse_identity_paths":identity_paths,
        "baseline_reuse_identity_diff_exit":0,
        "comparison_remote_at_pin":BASE,
        "predeclared_candidate_gate":{
            "initial_full_median_speed_mb_per_s_gte":10,
            "initial_full_median_peak_rss_wasm_ratio_lte":20,
            "initial_full_median_generated_rust_wasm_ratio_lte":30,
            "paired_median_time_ratio_lte_non_lua_both_scopes":1.05,
            "paired_median_time_ratio_lte_lua_both_scopes":1.10,
            "all_trials_reported":True,"independent_repeat_seeds":SEEDS,
            "long_term_speed_gte":100,"long_term_rss_lte":5,"long_term_size_lte":10},
        "candidate_commit":candidate_commit,"candidate_tree":candidate_tree,
        "baseline_build_receipt_sha256":sha(a.baseline_build_receipt),
        "candidate_build_receipt_sha256":sha(a.candidate_build_receipt),
        "release_build_flags":receipts["A"]["flags"],
        "compiler_sha256":{k:sha(v) for k,v in bins.items()},
        "os":platform.system(),"release":platform.release(),"arch":platform.machine(),
        "affinity_cpus":len(os.sched_getaffinity(0)),"seed":a.seed,"rounds":ROUNDS,
        "generator": "same C wait4 launcher; one fresh output per invocation",
        "timer_source_sha256":sha(timer_source),"input_receipt_sha256":sha(a.receipt),
        "warmup":"one unmeasured generation for each binary/workload/scope; no OS-cache flushing; fresh output each, warm rather than cold",
        "pair_order":"randomized block order within each round; balanced arm orientation 4/4 per workload/scope/type",
        "initial_free_bytes":free(tmp),"cpu_stat_before":cpu_stat(),
        "no_sample_exclusions":True
    })
    rows=[];pairs=[]
    with tempfile.TemporaryDirectory(prefix="igata-adjacent-timer-",dir=tmp) as bin_dir:
        timer=Path(bin_dir)/"generation-time"
        subprocess.run(["cc","-std=c11","-O2",timer_source,"-o",timer],check=True)
        with (out/"warmup.jsonl").open("x") as warm:
            for k in ("A","B"):
                for n in NAMES:
                    for scope in SCOPES:
                        free(tmp)
                        with tempfile.TemporaryDirectory(prefix="igata-warmup-",dir=tmp) as d:
                            project=Path(d)/"guest"
                            subprocess.run([bins[k],"compile",inputs/(n+".wasm"),"-o",project,
                                            *expected[n,scope]["compile_args"]],check=True)
                        json_line(warm,{"binary":k,"workload":n,"scope":scope,"exit":0,"timed":False})
        with (out/"rows.jsonl").open("x") as raw,(out/"pairs.jsonl").open("x") as paired:
            for block_index,block in enumerate(schedule,1):
                n,scope=block["workload"],block["scope"]
                known=expected[n,scope];input_bytes=known["input_wasm_bytes"]
                members={}
                load_before=list(os.getloadavg())
                cpu_before=cpu_stat()
                for member_index,arm in enumerate(block["order"],1):
                    free(tmp)
                    binary=bins["B" if arm=="B" else "A"]
                    with tempfile.TemporaryDirectory(prefix="igata-adjacent-",dir=tmp) as d:
                        project=Path(d)/"guest"
                        command=[timer,binary,"compile",inputs/(n+".wasm"),"-o",project,
                                 *known["compile_args"]]
                        before=time.monotonic_ns()
                        child=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.PIPE,check=False)
                        if child.returncode!=0:
                            failure={"block":block_index,"arm":arm,"exit":child.returncode,
                                     "stderr":child.stderr.decode(errors="replace")}
                            json_file(out/"failure.json",failure)
                            raise RuntimeError("generation failed; partial raw rows preserved")
                        elapsed,peak=map(int,child.stdout.split())
                        if elapsed<=0 or peak<=0:
                            raise RuntimeError("invalid measurement")
                        generated_bytes=sum(p.stat().st_size for p in project.rglob("*.rs") if p.is_file())
                    row={
                        "workload":n,"scope":scope,"arch":platform.machine(),"os":platform.system(),
                        "compile_args":known["compile_args"],"input_wasm_bytes":input_bytes,
                        "input_wasm_sha256":known["input_wasm_sha256"],"generated_rs_bytes":generated_bytes,
                        "rust_bytes_per_wasm_byte":round(generated_bytes/input_bytes,3),
                        "generate":{"ms":round(elapsed/1e6,3),"peak_kib":peak,
                                    "peak_rss_per_wasm_byte":round(peak*1024/input_bytes,3),
                                    "wasm_mb_per_s":round(input_bytes*1000/elapsed,6)},
                        "elapsed_ns":elapsed,"start_monotonic_ns":before,
                        "round":block["round"],"pair_kind":block["pair_kind"],"arm":arm,
                        "order":block["order"],"block_index":block_index,"member_index":member_index,
                    }
                    json_line(raw,row);rows.append(row);members[arm]=row
                control=block["pair_kind"]=="A/A"
                old,new=(members["A0"],members["A1"]) if control else (members["A"],members["B"])
                if old["generated_rs_bytes"]!=new["generated_rs_bytes"]:
                    raise RuntimeError("paired generated size differs")
                ratio=new["elapsed_ns"]/old["elapsed_ns"]
                r={"block_index":block_index,**block,"time_ratio":ratio,
                   "rss_ratio":new["generate"]["peak_kib"]/old["generate"]["peak_kib"],
                   "load_before":load_before,"cpu_stat_before":cpu_before,"cpu_stat_after":cpu_stat()}
                json_line(paired,r);pairs.append(r)
    assert len(rows)==320 and len(pairs)==160
    check_inputs(inputs,expected)
    # Complete tree checks are outside timing, against the actual exact
    # measured executable pair, all defaults and explicit 1/4/9 for all five.
    tree_count=0
    with (out/"tree-receipts.jsonl").open("x") as receipts_file:
        for n in NAMES:
            for scope in SCOPES:
                for jobs in (None,1,4,9):
                    recs={}
                    for k in ("A","B"):
                        free(tmp)
                        with tempfile.TemporaryDirectory(prefix="igata-earlydrop-tree-",dir=tmp) as d:
                            project=Path(d)/"guest"
                            extra=[] if jobs is None else ["--jobs",str(jobs)]
                            subprocess.run([bins[k],"compile",inputs/(n+".wasm"),"-o",project,
                                            *expected[n,scope]["compile_args"],*extra],check=True)
                            recs[k]=tree_receipt(project)
                    equal=recs["A"]==recs["B"]
                    json_line(receipts_file,{"workload":n,"scope":scope,"explicit_jobs":jobs,
                              "equal":equal,**{k:{a:b for a,b in v.items() if a!="entries"}
                                               for k,v in recs.items()}})
                    if not equal:
                        raise RuntimeError(f"output tree differs: {n}/{scope}/{jobs}")
                    tree_count+=1
    assert tree_count==40
    # Independently validate each 10-row round/arm as the standard report.
    js='''const fs=require("node:fs");const {splitReports}=require(process.argv[1]);
const rows=fs.readFileSync(process.argv[2],"utf8").trim().split("\\n").map(JSON.parse);
let groups=new Map();for(const r of rows){let k=JSON.stringify([r.round,r.pair_kind,r.arm]);if(!groups.has(k))groups.set(k,[]);groups.get(k).push(r);}
if(groups.size!==32)throw Error("expected 32 validator sets");for(const group of groups.values())splitReports(group);
console.log("32 strict ten-row reports validated");'''
    validation=subprocess.check_output(["node","-e",js,source/"scripts/workloads/check-generation.cjs",out/"rows.jsonl"],text=True)
    (out/"validator.txt").write_text(validation)
    stats=[]
    for n in NAMES:
        for scope in SCOPES:
            row={"workload":n,"scope":scope}
            for kind in KINDS:
                rs=[r for r in pairs if r["workload"]==n and r["scope"]==scope and r["pair_kind"]==kind]
                assert len(rs)==8
                rt=[r["time_ratio"] for r in rs];rp=[r["rss_ratio"] for r in rs]
                row[kind]={"time_ratio":dist(rt),"rss_ratio":dist(rp),
                           "outside_5_percent":sum(not 0.95<=x<=1.05 for x in rt),
                           "median_abs_log_time_ratio":statistics.median(abs(math.log(x)) for x in rt)}
            for arm in ("A","B"):
                rs=[r for r in rows if r["pair_kind"]=="A/B" and r["workload"]==n
                    and r["scope"]==scope and r["arm"]==arm]
                assert len(rs)==8
                # Strict report values remain in the raw rows; use full integer
                # inputs/elapsed/peak to evaluate gates without rounding.
                row[arm]={
                    "wasm_mb_per_s":dist([r["input_wasm_bytes"]*1000/r["elapsed_ns"] for r in rs]),
                    "peak_rss_per_wasm_byte":dist([r["generate"]["peak_kib"]*1024/r["input_wasm_bytes"] for r in rs]),
                    "rust_bytes_per_wasm_byte":dist([r["generated_rs_bytes"]/r["input_wasm_bytes"] for r in rs]),
                    "ms":dist([r["elapsed_ns"]/1e6 for r in rs]),
                    "count_initial_rss_lte_20":sum(r["generate"]["peak_kib"]*1024<=20*r["input_wasm_bytes"] for r in rs),
                    "count_initial_speed_gte_10":sum(r["input_wasm_bytes"]*1000>=10*r["elapsed_ns"] for r in rs),
                    "count_initial_size_lte_30":sum(r["generated_rs_bytes"]<=30*r["input_wasm_bytes"] for r in rs),
                }
            row["candidate_time_gate"] = row["A/B"]["time_ratio"]["median"] <= (1.10 if n=="lua" else 1.05)
            if scope=="full-module":
                row["candidate_initial_medians_gate"] = (row["B"]["wasm_mb_per_s"]["median"]>=10
                    and row["B"]["peak_rss_per_wasm_byte"]["median"]<=20
                    and row["B"]["rust_bytes_per_wasm_byte"]["median"]<=30)
            stats.append(row)
    json_file(out/"summary.json",stats)
    json_file(out/"completion.json",{"rows":len(rows),"pairs":len(pairs),
               "warmups":20,"strict_report_validator_sets":32,"output_tree_checks":tree_count,
               "final_free_bytes":free(tmp),"cpu_stat_after":cpu_stat()})
    print(validation.strip())
    print("320 timed rows, 160 adjacent pairs, 20 non-timed warmups, 40 tree checks; no exclusions")

if __name__=="__main__":
    main()
