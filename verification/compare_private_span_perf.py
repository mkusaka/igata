#!/usr/bin/env python3
"""Paired release check of the existing private-spans workload with two compilers.

Extract the test's actual WAT and driver construction instead of maintaining a
second benchmark fixture. Build generated guests independently with the same
ordinary Rust release profile. No compiler-generation time enters the timing.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import statistics
import subprocess

ROOT=Path(__file__).resolve().parents[1]
PATTERN=re.compile(r"^window (\w+) median (\S+) \[([^\]]+)\]$",re.M)
NAMES={"plain","fast","plainmixed","fastmixed","plainstore","faststore"}

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def replace_once(s,old,new):
    if s.count(old)!=1:raise RuntimeError(f"existing private-spans fixture changed: {old}")
    return s.replace(old,new,1)

def duration_ms(s):
    units={"ns":1e-6,"µs":1e-3,"us":1e-3,"ms":1.0,"s":1000.0}
    m=re.fullmatch(r"([0-9.]+)(ns|µs|us|ms|s)",s)
    if not m:raise ValueError(s)
    return float(m[1])*units[m[2]]

def run(cmd,**kw):
    r=subprocess.run([str(x) for x in cmd],check=True,text=True,stdout=subprocess.PIPE,
                     stderr=subprocess.STDOUT,**kw)
    print(r.stdout,end="")
    return r.stdout

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--before",type=Path,required=True)
    p.add_argument("--after",type=Path,required=True)
    p.add_argument("--output",type=Path,required=True)
    p.add_argument("--rounds",type=int,default=2)
    a=p.parse_args()
    if a.rounds<2:raise ValueError("at least two process rounds for alternating order")
    out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    test=ROOT/"tests/private_spans.rs";fixture=ROOT/"tests/fixtures/private_spans.in"
    source=test.read_text().split("#[test]",1)[0]
    source=replace_once(source,"fn compile(release: bool) {",
        "fn main() {\n    let release = true;\n    let args: Vec<_> = std::env::args_os().collect();")
    source=replace_once(source,'    let temp = std::env::temp_dir().join(format!("igata-spans-{}-{release}", std::process::id()));',
        "    let temp = std::path::PathBuf::from(&args[2]);")
    source=replace_once(source,"    igata::compile(&input, &out).unwrap();",
        '    assert!(Command::new(&args[1]).arg("compile").arg(&input).arg("-o").arg(&out).status().unwrap().success());')
    marker="    let mut cargo = Command::new(env!(\"CARGO\"));"
    if source.count(marker)!=1:raise ValueError("test cargo marker changed")
    source=source.split(marker,1)[0]+"}\n"
    (out/"fixtures").mkdir();(out/"fixtures/private_spans.in").write_bytes(fixture.read_bytes())
    generator=out/"generator.rs";generator.write_text(source)
    run(["rustc","--edition=2024",generator,"-o",out/"generator"],timeout=60)
    data={"existing_test_sha256":digest(test),"existing_driver_fixture_sha256":digest(fixture),
          "fixture_generator_sha256":digest(generator),"rounds":a.rounds,
          "toolchain":run(["rustc","--version"]).strip(),"compilers":{},"samples":{},"raw_samples_ms":{},"logs_sha256":{}}
    cases={}
    for label,compiler in (("before",a.before),("after",a.after)):
        compiler=compiler.resolve(strict=True)
        case=out/label
        run([out/"generator",compiler,case],timeout=120)
        guest=case/"out";target=case/"target"
        env=dict(os.environ);env.update(CARGO_TARGET_DIR=str(target),CARGO_BUILD_JOBS="1",
            CARGO_INCREMENTAL="0",CARGO_PROFILE_RELEASE_DEBUG="0")
        run(["cargo","generate-lockfile","--offline"],cwd=guest,env=env,timeout=60)
        run(["cargo","build","--release","--locked","--offline"],cwd=guest,env=env,timeout=180)
        exe=target/"release/igata-guest"
        data["compilers"][label]={"compiler_sha256":digest(compiler),
            "input_wat_sha256":digest(case/"spans.wat"),"driver_sha256":digest(guest/"src/main.rs"),
            "runtime_sha256":digest(guest/"src/runtime.rs"),"manifest_sha256":digest(guest/"Cargo.toml"),
            "generated_release_executable_sha256":digest(exe)}
        cases[label]=exe
        data["samples"][label]=[]; data["raw_samples_ms"][label]=[]
    old,new=data["compilers"]["before"],data["compilers"]["after"]
    if any(old[k]!=new[k] for k in ("input_wat_sha256","driver_sha256","manifest_sha256")):
        raise RuntimeError("paired workload or release manifest changed")
    for r in range(a.rounds):
        for label in (("before","after") if r%2==0 else ("after","before")):
            log=run([cases[label]],timeout=240)
            logfile=out/f"{label}-{r}.log";logfile.write_text(log)
            data["logs_sha256"][logfile.name]=digest(logfile)
            row={}; raw={}
            for name,dur,values in PATTERN.findall(log):
                if name in row:raise RuntimeError("duplicate existing benchmark workload")
                row[name]=duration_ms(dur);raw[name]=[duration_ms(x.strip()) for x in values.split(",")]
                if len(raw[name])!=11 or abs(statistics.median(raw[name])-row[name])>1e-6:
                    raise RuntimeError("missing or inconsistent eleven original samples")
            if row.keys()!=NAMES or any(v<=0 for v in row.values()):
                raise RuntimeError("missing existing benchmark workload result")
            data["samples"][label].append(row);data["raw_samples_ms"][label].append(raw)
    data["median_ms"]={label:{name:statistics.median(row[name] for row in rows)
                              for name in sorted(NAMES)} for label,rows in data["samples"].items()}
    data["candidate_over_baseline"]={name:
        data["median_ms"]["after"][name]/data["median_ms"]["before"][name]
        for name in sorted(NAMES)}
    data["status"]="measured_review_ratios"
    (out/"evidence.json").write_text(json.dumps(data,indent=2)+"\n")
    print(json.dumps(data,indent=2))

if __name__=="__main__":
    main()
