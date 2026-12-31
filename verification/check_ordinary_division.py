#!/usr/bin/env python3
"""Ordinary Cargo checks of each exact actual division proof artifact."""
from __future__ import annotations
import argparse,hashlib,json,os,subprocess
from pathlib import Path

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=Path);p.add_argument("--cargo",default="cargo")
    a=p.parse_args();out=a.output.resolve();e=json.loads((out/"evidence.json").read_text())
    template=Path(__file__).with_name("division_consumer.rs.in").read_text()
    rows={}
    for op,info in e["operators"].items():
        case=out/op;guest=case/"guest"
        files={"src/part0.rs":"part_sha256","src/runtime.rs":"runtime_sha256",
            "src/lib.rs":"lib_sha256","Cargo.toml":"manifest_sha256"}
        def check():
            if any(sha(guest/n)!=info[k] for n,k in files.items()):raise RuntimeError("actual artifact changed")
        check()
        consumer=case/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
        (consumer/"Cargo.toml").write_text('[package]\nname="division-ordinary-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
        (consumer/"src/main.rs").write_text(template.replace("@OP@",op))
        env=dict(os.environ);env.update(CARGO_TARGET_DIR=str(case/"ordinary-target"),
            CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
        version=subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip()
        subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
        r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,
            text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
        (case/"ordinary-run.log").write_text(r.stdout)
        print(r.stdout,end="")
        overflow_cases={"i32_div_s":9,"i64_div_s":3}.get(op,0)
        trap_cases=(144 if op.startswith("i32_") else 36)+overflow_cases
        if f"division {op}: 864 ordinary result/fuel/state cases pass ({trap_cases} arithmetic traps; {overflow_cases} signed overflows)" not in r.stdout:
            raise RuntimeError("missing actual ordinary case summary")
        check()
        rows[op]={"exit":0,"cases":864,"arithmetic_traps":trap_cases,"signed_overflows":overflow_cases,"cargo_version":version,
            **{k:info[k] for k in files.values()},"log_sha256":hashlib.sha256(r.stdout.encode()).hexdigest()}
    (out/"ordinary-evidence.json").write_text(json.dumps({"operators":rows,"total_cases":864*len(rows)},indent=2)+"\n")
if __name__=="__main__":main()
