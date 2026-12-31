#!/usr/bin/env python3
"""Diagnostic-only Lua generation phase measurements under exact policy variants.
Never substitute these perturbed procfs observations for official timings.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import random
import shutil
import statistics
import subprocess
import tempfile

POLICIES=("baseline","compact")
SCOPES=("full-module","entry-filtered")
ROUNDS=8
SEED=20270105
MIN_FREE=42*1024**3//10
LUA_SHA="9234df235b3a8dd74a28a3c0443dd18128037bed13e01bb6667736cb8e74ebf8"
REQUIRED_FIELDS=("vm_rss_kib","vm_hwm_kib","rss_anon_kib","rss_file_kib","threads")

def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def json_file(p,value):
    with p.open("x") as f: print(json.dumps(value,sort_keys=True,indent=2),file=f)

def json_line(f,value):
    print(json.dumps(value,sort_keys=True),file=f,flush=True)

def free(tmp):
    n=shutil.disk_usage(tmp).free
    if n<=MIN_FREE:raise RuntimeError(f"disk safety guard: {n}")
    return n

def tree(root):
    entries=[]; digest=hashlib.sha256();length=0
    for p in sorted(root.rglob("*")):
        if p.is_symlink():raise RuntimeError("unexpected symlink")
        if p.is_file():
            name=p.relative_to(root).as_posix();h=sha(p);size=p.stat().st_size
            entries.append((name,size,h));length+=size
            digest.update(name.encode()+b"\0"+h.encode()+b"\n")
        elif not p.is_dir():raise RuntimeError("unexpected file type")
    assert entries
    return {"sha256":digest.hexdigest(),"bytes":length,"files":len(entries),"entries":entries}

def compact_tree(receipt):
    return {k:v for k,v in receipt.items() if k!="entries"}

def summary(events, policy, scope, observed, wait4_elapsed_ns, wait4_peak_kib):
    fixed=("emit_start","after_input_read","after_module_parse","after_private_validation","schedule",
           "before_plan","after_plan","before_lower_all","after_lower_all","before_commit","after_commit")
    def one(name):
        here=[e for e in events if e["phase"]==name]
        assert len(here)==1
        return here[0]
    for name in fixed:one(name)
    assert all(e["policy"]==policy for e in events)
    missing=[{"event_index":i,"phase":e["phase"],"batch":e["batch"],
              "fields":[k for k in REQUIRED_FIELDS if not isinstance(e.get(k),int) or e[k]<0]}
             for i,e in enumerate(events)]
    missing=[r for r in missing if r["fields"]]
    if missing:
        raise RuntimeError(f"required sampled procfs fields missing/invalid: {missing}")
    assert all(a["elapsed_ns"]<=b["elapsed_ns"] for a,b in zip(events,events[1:]))
    # Linux procfs snapshots are not a monotonic high-water history:
    # https://github.com/torvalds/linux/blob/v6.18/fs/proc/task_mmu.c
    # https://man7.org/linux/man-pages/man5/proc_pid_status.5.html
    # Keep every decrease, with both samples, and report the maximum
    # *sampled* value. Do not impose a relation to wait4's process peak.
    hwm_decreases=[{"from_index":i,"from_phase":a["phase"],"from_batch":a["batch"],
                    "from_kib":a["vm_hwm_kib"],"to_index":i+1,"to_phase":b["phase"],
                    "to_batch":b["batch"],"to_kib":b["vm_hwm_kib"]}
                   for i,(a,b) in enumerate(zip(events,events[1:]))
                   if b["vm_hwm_kib"]<a["vm_hwm_kib"]]
    assert wait4_elapsed_ns>0 and wait4_peak_kib>0
    selected=[e for e in events if e["phase"]=="batch_selected"]
    assert [e["batch"] for e in selected]==list(range(len(selected)))
    assert sum(e["extra"]["body_count"] for e in selected)==755
    assert sum(e["extra"]["encoded_bytes"] for e in selected)==496713
    assert one("after_lower_all")["extra"]["batch_count"]==len(selected)
    limits=one("schedule")["extra"]
    available=observed
    jobs=min(64,max(1,available))
    enabled=policy=="compact" and scope=="full-module"
    expected={"jobs":jobs,"body_cap":jobs*32,"encoded_cap":min(jobs,8)*256*1024,
              "encoded_body_bytes":496713,"compact_enabled":enabled}
    if limits!=expected:raise RuntimeError(f"actual policy schedule unexpected: {limits} vs {expected}")
    per=[]
    previous_totals=(0,0,0)
    for i,sel in enumerate(selected):
        stages={}
        for phase in ("before_lower_batch","batch_selected","after_lower_batch","after_emit_batch"):
            matches=[e for e in events if e["batch"]==i and e["phase"]==phase]
            assert len(matches)==1;stages[phase]=matches[0]
        before,after,emit=(stages[k] for k in ("before_lower_batch","after_lower_batch","after_emit_batch"))
        count=sel["extra"]["body_count"]
        assert after["extra"]["result_count"]==count
        assert before["extra"]["remaining"]-emit["extra"]["remaining"]==count
        extra=after["extra"]
        totals=(extra["trim_attempts_total"],extra["trim_before_capacity_total"],extra["trim_after_capacity_total"])
        assert all(a<=b for a,b in zip(previous_totals,totals))
        assert totals[1]>=totals[2]
        assert totals[1]-totals[2]==extra["trim_saved_capacity_total"]
        if not enabled:assert totals==(0,0,0)
        delta=tuple(b-a for a,b in zip(previous_totals,totals))
        assert delta[1]>=delta[2]
        previous_totals=totals
        per.append({"batch":i,**sel["extra"],"lower_ns":after["elapsed_ns"]-before["elapsed_ns"],
            "trim_attempts":delta[0],"trim_before_capacity":delta[1],"trim_after_capacity":delta[2],
            "trim_saved_capacity":delta[1]-delta[2],
            "emit_ns":emit["elapsed_ns"]-after["elapsed_ns"],
            "before_hwm_kib":before["vm_hwm_kib"],"after_lower_hwm_kib":after["vm_hwm_kib"],
            "after_emit_hwm_kib":emit["vm_hwm_kib"],
            "retained_code_len":after["extra"]["retained_code_len"],
            "retained_code_capacity":after["extra"]["retained_code_capacity"],
            "retained_rss_kib":after["vm_rss_kib"],"after_emit_rss_kib":emit["vm_rss_kib"]})
    high=max(e["vm_hwm_kib"] for e in events)
    first=next(e for e in events if e["vm_hwm_kib"]==high)
    return {"schedule":limits,"batch_count":len(per),
        "trim_attempts_total":previous_totals[0],"trim_before_capacity_total":previous_totals[1],
        "trim_after_capacity_total":previous_totals[2],"trim_saved_capacity_total":previous_totals[1]-previous_totals[2],
        "peak_encoded_batch_bytes":max(e["encoded_bytes"] for e in per),
        "selected_worker_sum":sum(e["workers"] for e in per if e["workers"]>=2),
        "retained_code_capacity_peak":max(e["retained_code_capacity"] for e in per),
        "retained_code_len_peak":max(e["retained_code_len"] for e in per),
        "before_lower_hwm_kib":one("before_lower_all")["vm_hwm_kib"],
        "after_lower_hwm_kib":one("after_lower_all")["vm_hwm_kib"],
        "after_commit_hwm_kib":one("after_commit")["vm_hwm_kib"],
        "peak_sampled_hwm_kib":high,"first_peak_phase":first["phase"],"first_peak_batch":first["batch"],
        "max_sampled_rss_kib":max(e["vm_rss_kib"] for e in events),
        "hwm_decrease_count":len(hwm_decreases),"hwm_decreases":hwm_decreases,
        "diagnostic_wait4_peak_kib":wait4_peak_kib,"diagnostic_wait4_elapsed_ns":wait4_elapsed_ns,
        "max_rss_anon_kib":max(e["rss_anon_kib"] for e in events),
        "max_rss_file_kib":max(e["rss_file_kib"] for e in events),
        "parse_and_input_ns":one("after_module_parse")["elapsed_ns"]-one("emit_start")["elapsed_ns"],
        "plan_ns":one("after_plan")["elapsed_ns"]-one("before_plan")["elapsed_ns"],
        "lower_with_probe_ns":sum(b["lower_ns"] for b in per),
        "emit_with_probe_ns":sum(b["emit_ns"] for b in per),
        "commit_probe_ns":one("after_commit")["elapsed_ns"]-one("before_commit")["elapsed_ns"],
        "total_instrumented_ns":one("after_commit")["elapsed_ns"]-one("emit_start")["elapsed_ns"],
        "per_batch":per}

def main():
    p=argparse.ArgumentParser()
    for k in ("baseline","previous_probe","probe","source","lua","out","tmp"):
        p.add_argument("--"+k.replace("_","-"),type=Path,required=True)
    for k in ("baseline","previous_probe","probe"):
        p.add_argument("--"+k.replace("_","-")+"-build-receipt",type=Path,required=True)
    a=p.parse_args()
    out=a.out.resolve();tmp=a.tmp.resolve();source=a.source.resolve();lua=a.lua.resolve()
    baseline=a.baseline.resolve()
    binaries={"baseline":baseline}
    observed=len(os.sched_getaffinity(0))
    if observed!=9:raise RuntimeError("expected nine CPU affinity for exact workload schedule; report and repin")
    if sha(lua)!=LUA_SHA:raise RuntimeError("incorrect Lua input")
    assert len({sha(p) for p in [baseline,a.previous_probe,a.probe]})==3
    all_binaries={**binaries,"previous_probe":a.previous_probe.resolve(),"probe":a.probe.resolve()}
    receipt_paths={k:getattr(a,k+"_build_receipt").resolve() for k in all_binaries}
    receipts={k:json.loads(v.read_text()) for k,v in receipt_paths.items()}
    for k,binary in all_binaries.items():
        r=receipts[k]
        assert r["actual_root_compiled"] is True and r["exit"]==0 and r["binary_sha256"]==sha(binary)
        commit=subprocess.check_output(["git","-C",source,"rev-parse",r["commit"]],text=True).strip()
        tree_id=subprocess.check_output(["git","-C",source,"rev-parse",r["commit"]+"^{tree}"],text=True).strip()
        assert commit==r["commit"] and tree_id==r["tree"]
        assert r["flags"]==receipts["baseline"]["flags"]
    assert subprocess.check_output(["git","-C",source,"rev-parse","HEAD"],text=True).strip()==receipts["probe"]["commit"]
    assert not subprocess.check_output(["git","-C",source,"status","--porcelain"],text=True).strip()
    delta=subprocess.check_output(["git","-C",source,"diff","--name-only",receipts["previous_probe"]["commit"],receipts["probe"]["commit"]],text=True).splitlines()
    assert set(delta)=={"src/generation_probe.rs","src/lib.rs","src/partition.rs"}
    out.mkdir(exist_ok=False)
    env=dict(os.environ);env.pop("IGATA_PHASE_POLICY",None)
    args={"full-module":[],"entry-filtered":["--entry","_llvm_bswap_i32","--entry","_memcpy","--entry","_memset"]}
    rng=random.Random(SEED)
    orientation={}
    for scope in SCOPES:
        v=[False]*(ROUNDS//2)+[True]*(ROUNDS//2);rng.shuffle(v);orientation[scope]=v
    schedule=[]
    for r in range(1,ROUNDS+1):
        scopes=list(SCOPES);rng.shuffle(scopes)
        for scope in scopes:
            arms=["baseline","compact"]
            if orientation[scope][r-1]:arms.reverse()
            schedule.extend({"round":r,"policy":k,"scope":scope,"order":arms} for k in arms)
    json_file(out/"metadata.json",{"kind":"instrumented diagnostic, no official timing",
        "seed":SEED,"rounds":ROUNDS,"affinity_cpu_count":observed,"input_sha256":LUA_SHA,
        "reference_binary_sha256":{k:sha(v) for k,v in binaries.items()},"probe_binary_sha256":sha(a.probe),
        "build_receipt_hashes":{k:sha(v) for k,v in receipt_paths.items()},
        "compiler_source_commits":{k:r["commit"] for k,r in receipts.items()},
        "compiler_source_trees":{k:r["tree"] for k,r in receipts.items()},
        "release_build_flags":receipts["baseline"]["flags"],
        "probe_commit":subprocess.check_output(["git","-C",source,"rev-parse","HEAD"],text=True).strip(),
        "probe_tree":subprocess.check_output(["git","-C",source,"rev-parse","HEAD^{tree}"],text=True).strip(),
        "compiler_args":args,"limitations":"sampled procfs counters may decrease/inexact; all decreases retained, sampled maxima only; logging overhead, retained string capacities not allocator totals; diagnostic wait4 peak separate from official timing",
        "why_hwm_not_monotonic":["https://github.com/torvalds/linux/blob/v6.18/fs/proc/task_mmu.c",
                                 "https://man7.org/linux/man-pages/man5/proc_pid_status.5.html"],
        "timer_source_sha256":sha(source/"scripts/workloads/generation-time.c"),
        "plan":"8 balanced adjacent pairs per scope, same diagnostic binary, separate production reference; no excluded timed diagnostic samples",
        "compaction_threshold":"finished String slack >=4096 bytes and >=ceil(length/4), only default full generation in 128-512 KiB body window; baseline worker/batch unchanged"})
    json_file(out/"schedule.json",schedule)
    refs={}
    with (out/"reference-trees.jsonl").open("x") as f:
        for scope in SCOPES:
            free(tmp)
            with tempfile.TemporaryDirectory(prefix="igata-compaction-ref-",dir=tmp) as d:
                project=Path(d)/"guest"
                subprocess.run([baseline,"compile",lua,"-o",project,*args[scope]],env=env,check=True)
                rec=tree(project)
            refs[scope]=rec
            json_line(f,{"reference":"exact original production baseline","scope":scope,**compact_tree(rec)})
    summaries=[]
    with tempfile.TemporaryDirectory(prefix="igata-phase-wait4-",dir=tmp) as timer_dir, (out/"events.jsonl").open("x") as events_file,(out/"runs.jsonl").open("x") as runs_file:
        timer=Path(timer_dir)/"generation-time"
        subprocess.run(["cc","-std=c11","-O2",source/"scripts/workloads/generation-time.c","-o",timer],check=True)
        for run in schedule:
            policy,scope=run["policy"],run["scope"]
            free(tmp)
            with tempfile.TemporaryDirectory(prefix="igata-phase-probe-",dir=tmp) as d:
                project=Path(d)/"guest"
                command=[timer,a.probe.resolve(),"compile",lua,"-o",project,*args[scope]]
                child=subprocess.run(command,env={**env,"IGATA_PHASE_POLICY":policy},capture_output=True)
                events=[]
                for line in child.stderr.decode(errors="replace").splitlines():
                    if line.startswith("IGATA_PHASE "):
                        event=json.loads(line[len("IGATA_PHASE "):])
                        events.append(event);json_line(events_file,{**run,**event})
                if child.returncode!=0:
                    json_file(out/"failure.json",{**run,"exit":child.returncode,
                              "stderr":child.stderr.decode(errors="replace")})
                    raise RuntimeError("diagnostic exited nonzero")
                wait4_elapsed_ns,wait4_peak_kib=map(int,child.stdout.split())
                rec=tree(project)
            if rec!=refs[scope]:
                json_file(out/"mismatch.json",{**run,"reference":compact_tree(refs[scope]),
                          "diagnostic":compact_tree(rec)})
                raise RuntimeError("diagnostic output not equal to exact production reference")
            try:
                result={**run,**summary(events,policy,scope,observed,wait4_elapsed_ns,wait4_peak_kib),
                        "tree":compact_tree(rec),"tree_equal":True}
            except Exception as exc:
                json_file(out/"validation-failure.json",{**run,"reason":str(exc),
                         "events_retained":len(events),"tree_equal":True})
                raise
            json_line(runs_file,result);summaries.append(result)
    assert len(summaries)==32
    pair_rows=[]
    idx={(r["round"],r["scope"],r["policy"]):r for r in summaries}
    assert len(idx)==32
    for r in range(1,ROUNDS+1):
        for scope in SCOPES:
            old,new=(idx[r,scope,k] for k in POLICIES)
            assert old["retained_code_len_peak"]==new["retained_code_len_peak"]
            assert [b["retained_code_len"] for b in old["per_batch"]]==[b["retained_code_len"] for b in new["per_batch"]]
            ratios={k:new[k]/old[k] for k in ("diagnostic_wait4_peak_kib","diagnostic_wait4_elapsed_ns",
                       "retained_code_capacity_peak","lower_with_probe_ns")}
            pair_rows.append({"round":r,"scope":scope,"order":old["order"],"ratios":ratios})
    with (out/"paired-diagnostics.jsonl").open("x") as f:
        for row in pair_rows:json_line(f,row)
    aggregate=[]
    fields=("batch_count","peak_encoded_batch_bytes","selected_worker_sum","retained_code_capacity_peak",
            "trim_attempts_total","trim_before_capacity_total","trim_after_capacity_total","trim_saved_capacity_total",
            "retained_code_len_peak","before_lower_hwm_kib","after_lower_hwm_kib","after_commit_hwm_kib",
            "peak_sampled_hwm_kib","max_sampled_rss_kib","hwm_decrease_count",
            "diagnostic_wait4_peak_kib","diagnostic_wait4_elapsed_ns",
            "max_rss_anon_kib","max_rss_file_kib","parse_and_input_ns","plan_ns",
            "lower_with_probe_ns","emit_with_probe_ns","commit_probe_ns","total_instrumented_ns")
    for k in POLICIES:
        for scope in SCOPES:
            rs=[r for r in summaries if r["policy"]==k and r["scope"]==scope]
            assert len(rs)==ROUNDS
            row={"policy":k,"scope":scope,"first_peak_phases":[r["first_peak_phase"] for r in rs]}
            for field in fields:
                values=[r[field] for r in rs]
                row[field]={"min":min(values),"median":statistics.median(values),"max":max(values),"samples":values}
            aggregate.append(row)
    json_file(out/"summary.json",aggregate)
    pair_summary=[]
    for scope in SCOPES:
        rs=[r for r in pair_rows if r["scope"]==scope]
        assert len(rs)==ROUNDS
        row={"scope":scope}
        for k in rs[0]["ratios"]:
            vals=[r["ratios"][k] for r in rs]
            row[k]={"min":min(vals),"median":statistics.median(vals),"max":max(vals),"samples":vals}
        pair_summary.append(row)
    json_file(out/"paired-summary.json",pair_summary)
    json_file(out/"completion.json",{"runs":len(summaries),"reference_trees":len(refs),"paired_runs":len(pair_rows),
                                     "all_output_trees_equal":True,"diagnostic_not_official_timing":True,"final_free_bytes":free(tmp)})
    print("32 diagnostic-only runs, 16 adjacent pairs, two exact production reference trees, all emitted trees equal")

if __name__=="__main__":
    main()
