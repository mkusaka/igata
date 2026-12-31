#!/usr/bin/env python3
"""Ordinary consumer of one independently decoded and proved Wasm artifact."""
from __future__ import annotations
import argparse,hashlib,json,os,re,subprocess
from pathlib import Path
from typed_scalar_wasm import decode
from verify_compare_convert import OPS
from verify_typed_scalar import checked_bindings
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=Path);p.add_argument("--cargo",default="cargo")
    a=p.parse_args();out=a.output.resolve()
    e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_named_typed_scalar_artifact":raise RuntimeError("no complete verified typed scalar artifact")
    raw=(out/"input.wasm").read_bytes()
    if hashlib.sha256(raw).hexdigest()!=e["input_sha256"] or sha(out/"decoded.json")!=e["decoded_sha256"]:
        raise RuntimeError("source input/decoded identity mismatch")
    source=decode(raw)
    if [f.index for f in source]!=[f["index"] for f in e["functions"]]:raise RuntimeError("function registry mismatch")
    for f,row in zip(source,e["functions"]):
        if any(row[key]!=value for key,value in f.record().items()):raise RuntimeError("decoded function discrepancy")
        r=row["results"]
        if set(r)!={"positive","wrong_value","wrong_fuel"} or r["positive"]["exit"]!=0 or r["positive"]["errors"]!=0 or any(
            r[n]["exit"]!=1 or r[n]["errors"]!=1 or r[n]["verified"]!=r["positive"]["verified"]-1 or not r[n]["expected_diagnostic"]
            for n in ("wrong_value","wrong_fuel")):raise RuntimeError("incomplete proof gate")
    guest=out/"guest"
    files={"src/part0.rs":"part_sha256","src/runtime.rs":"runtime_sha256","src/lib.rs":"lib_sha256","Cargo.toml":"manifest_sha256"}
    def check():
        if any(sha(guest/n)!=e[k] for n,k in files.items()):raise RuntimeError("actual artifact changed")
    check()
    bindings=checked_bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),source)
    for f,row in zip(source,e["functions"]):
        disp,export,func,target=bindings[f.index]
        if row["dispatcher_index"]!=target or row["export_lookup"]!=export or row["func_entry"]!=func or row["actual_dispatch_sha256"]!=hashlib.sha256(disp[1].encode()).hexdigest():
            raise RuntimeError("actual binding receipt changed")
        for name,h in row["proof_candidates_sha256"].items():
            if sha(out/f"f{f.index}"/f"{name}.rs")!=h:
                raise RuntimeError("proof annotation source changed")
    for name,h in e["source_semantics_artifacts"].items():
        if sha(out/"source-model"/name)!=h:raise RuntimeError("verified source export changed")
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    template=Path(__file__).with_name("compare_convert_consumer.rs.in").read_text()
    helpers,sep,_=template.partition("fn main() {")
    if not sep:raise RuntimeError("ordinary reference template unavailable")
    lines=[]
    for f in source:
        if f.canonical_op not in OPS:raise RuntimeError("ordinary reference unsupported")
        if f.arity==2:
            suffix=f.canonical_op.split("_",1)[1]
            lines.append(f'''
    let mut cases=0;
    for a in VALUES {{for b in VALUES {{for fuel in 0u64..=5 {{
        check("{f.export}",&[a,b],expected_binary({f.input_bits},"{suffix}",a,b),fuel,3);
        cases+=1;
    }}}}}}
    println!("{f.export}: {{cases}} ordinary result/fuel/state cases pass");total+=cases;''')
        else:
            lines.append(f'''
    let mut cases=0;
    for a in VALUES {{for fuel in 0u64..=5 {{
        check("{f.export}",&[a],expected_unary("{f.canonical_op}",a),fuel,2);cases+=1;
    }}}}
    println!("{f.export}: {{cases}} ordinary result/fuel/state cases pass");total+=cases;''')
    expected={f.export:1536 if f.arity==2 else 96 for f in source};total=sum(expected.values())
    code=helpers+"fn main() {\n    let mut total=0;"+''.join(lines)+f'''
    assert_eq!(total,{total});
    println!("typed scalar automatic consumer: {{total}} actual ordinary cases pass");
}}
'''
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="typed-scalar-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ);env.update(CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    version=subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip()
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    package_names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if package_names!=["typed-scalar-consumer","igata-guest"]:raise RuntimeError("ordinary dependency graph expanded")
    (out/"ordinary-tree.log").write_text(tree)
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
    (out/"ordinary-run.log").write_text(r.stdout);print(r.stdout,end="")
    actual={n:int(c) for n,c in re.findall(r"(?m)^([A-Za-z_][A-Za-z0-9_]*): (\d+) ordinary result/fuel/state cases pass$",r.stdout)}
    if actual!=expected or f"typed scalar automatic consumer: {total} actual ordinary cases pass" not in r.stdout:
        raise RuntimeError("ordinary result coverage differs")
    check()
    receipt={"exit":0,"cases":actual,"total_cases":total,"cargo_version":version,"ordinary_tree_packages":package_names,
        "ordinary_tree_sha256":hashlib.sha256(tree.encode()).hexdigest(),"ordinary_log_sha256":hashlib.sha256(r.stdout.encode()).hexdigest(),
        **{key:e[key] for key in files.values()}}
    (out/"ordinary-evidence.json").write_text(json.dumps(receipt,indent=2)+"\n")
if __name__=="__main__":main()
