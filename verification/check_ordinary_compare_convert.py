#!/usr/bin/env python3
"""Run one ordinary Cargo consumer of the exact combined proof guest."""
from __future__ import annotations
import argparse,hashlib,json,os,re,subprocess
from pathlib import Path
from verify_compare_convert import OPS
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=Path);p.add_argument("--cargo",default="cargo")
    a=p.parse_args();out=a.output.resolve();e=json.loads((out/"evidence.json").read_text())
    if set(e["operators"])!=set(OPS):raise RuntimeError("ordinary combined verification needs all proved exports")
    guest=out/"guest"
    files={"src/part0.rs":"part_sha256","src/runtime.rs":"runtime_sha256",
        "src/lib.rs":"lib_sha256","Cargo.toml":"manifest_sha256"}
    def check():
        if any(sha(guest/n)!=e[k] for n,k in files.items()):raise RuntimeError("actual combined artifact changed")
    check()
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"Cargo.toml").write_text('[package]\nname="compare-convert-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    (consumer/"src/main.rs").write_text(Path(__file__).with_name("compare_convert_consumer.rs.in").read_text())
    env=dict(os.environ);env.update(CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    version=subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip()
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    (out/"ordinary-tree.log").write_text(tree)
    package_names=[line.split()[0] for line in tree.splitlines() if line.strip()]
    if package_names!=["compare-convert-consumer","igata-guest"]:raise RuntimeError("ordinary dependency graph expanded")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,
        stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
    (out/"ordinary-run.log").write_text(r.stdout);print(r.stdout,end="")
    actual=dict((name,int(count)) for name,count in re.findall(r"(?m)^(i\w+): (\d+) ordinary result/fuel/state cases pass$",r.stdout))
    expected={op:1536 if row[3]==2 else 96 for op,row in OPS.items()}
    if actual!=expected or "combined compare/conversion: 31680 actual ordinary cases pass" not in r.stdout:
        raise RuntimeError("ordinary coverage summary mismatch")
    check()
    receipt={"exit":0,"cases":actual,"total_cases":sum(actual.values()),"cargo_version":version,
        "ordinary_tree_packages":package_names,"ordinary_tree_sha256":hashlib.sha256(tree.encode()).hexdigest(),
        "ordinary_log_sha256":hashlib.sha256(r.stdout.encode()).hexdigest(),
        **{k:e[k] for k in files.values()}}
    (out/"ordinary-evidence.json").write_text(json.dumps(receipt,indent=2)+"\n")
if __name__=="__main__":main()
