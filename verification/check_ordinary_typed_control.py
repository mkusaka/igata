#!/usr/bin/env python3
"""Independent ordinary Cargo counterpart of the verified mixed control module."""
from __future__ import annotations
import argparse,hashlib,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import HERE,digest
from typed_control_wasm import decode
from verify_typed_control import bindings
from verify_typed_scalar import put

def sha(p):return digest(p.read_bytes())
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo")
    p.add_argument("--target-dir",type=pathlib.Path,help="optional fresh scratch target; generated sources/locks/receipts remain under output")
    a=p.parse_args();out=a.output.resolve()
    e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_named_typed_control_artifact":raise RuntimeError("missing completed control proof")
    if sha(out/"input.wasm")!=e["input_sha256"] or sha(out/"decoded.json")!=e["decoded_sha256"]:
        raise RuntimeError("control input identity changed")
    source=decode((out/"input.wasm").read_bytes());guest=out/"guest"
    def check():
        if any(sha(guest/n)!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("ordinary control artifact changed")
    check();bound=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),source)
    if len(source)!=len(e["functions"]):raise RuntimeError("control proof registry mismatch")
    for f,row in zip(source,e["functions"]):
        if any(row[k]!=v for k,v in f.record().items()):raise RuntimeError("independent control input differs")
        (_,body),func,target=bound[f.index]
        if row["actual_dispatch_sha256"]!=digest(body.encode()) or row["dispatcher_index"]!=target or row["func_entry"]!=func:
            raise RuntimeError("actual control dispatcher differs")
        for name,h in row["candidates"].items():
            if sha(out/f"f{f.index}"/(name+".rs"))!=h:raise RuntimeError("control proof candidate changed")
        r=row["results"]
        if set(r)!={"positive","wrong_value","wrong_fuel"} or r["positive"]["exit"]!=0 or r["positive"]["errors"]!=0 or any(
            r[n]["exit"]!=1 or r[n]["errors"]!=1 or r[n]["verified"]!=r["positive"]["verified"]-1 or not r[n]["expected_diagnostic"]
            for n in ("wrong_value","wrong_fuel")):raise RuntimeError("control proof gate incomplete")
    for n,h in e["source_artifacts"].items():
        if sha(out/"source-model"/n)!=h:raise RuntimeError("independent control proof export changed")
    common,sep,_=(HERE/"countdown_consumer.rs").read_text().partition("fn main() {")
    if not sep:raise RuntimeError("ordinary countdown reference unavailable")
    lines=[];expected={}
    for f in source:
        if f.kind=="branch":
            lines.append(f'''
            {{ let mut cases=0usize;
            for raw in [0u64,1,u32::MAX as u64,1u64<<32,u64::MAX] {{
                let taken=raw as u32!=0;
                let cost=if taken {{5}} else {{8}};
                for fuel in 0u64..=10 {{
                    let mut vm=Instance::new((),Limits::default()).unwrap();
                    let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();
                    vm.rt.limits.fuel=fuel;
                    let actual=vm.invoke("{f.export}",&[raw]);
                    if fuel>=cost {{
                        assert_eq!(actual,Ok(vec![if taken {{{f.taken}u64}} else {{{f.not_taken}u64}}]));
                        assert_eq!(vm.rt.limits.fuel,fuel-cost);
                    }} else {{
                        assert_eq!(actual,Err(Trap::FuelExhausted));
                        let left=if fuel<4 {{fuel}} else if !taken && fuel<7 {{fuel-4}} else {{0}};
                        assert_eq!(vm.rt.limits.fuel,left);
                    }}
                    assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);cases+=1;
                }}
            }}
            println!("{f.export}: {{cases}} ordinary control result/fuel/state cases pass");total+=cases;
            }}''')
            expected[f.export]=55
        else:
            lines.append(f'''
            {{ let mut cases=0usize;
            let fixed=[0u64,1,2,3,4,5,6,7,8,9,10,11,12,13,15,16,17,100,800,1000];
            for raw in [0u64,1,2,63,64,65,127,128,1000,1u64<<32,(1u64<<32)+65,u64::MAX] {{
                let n=raw as u32 as u64;
                let mut fuels=fixed.to_vec();if n<=1000 {{let total=12*n+9;fuels.extend([total-1,total,total+1]);}}
                for fuel in fuels {{
                    let mut vm=Instance::new((),Limits::default()).unwrap();
                    let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();
                    vm.rt.limits.fuel=fuel;
                    let (result,remaining)=expected(raw,fuel);
                    assert_eq!(vm.invoke("{f.export}",&[raw]),result);
                    assert_eq!(vm.rt.limits.fuel,remaining);
                    assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);cases+=1;
                }}
            }}
            println!("{f.export}: {{cases}} ordinary control result/fuel/state cases pass");total+=cases;
            }}''')
            expected[f.export]=273
    total=sum(expected.values())
    code=common+"fn main() { let mut total=0usize;\n"+"".join(lines)+f'\nassert_eq!(total,{total});println!("typed control ordinary: {{total}} cases pass");\n}}\n'
    c=out/"ordinary-consumer";(c/"src").mkdir(parents=True,exist_ok=False)
    (c/"src/main.rs").write_text(code)
    (c/"Cargo.toml").write_text('[package]\nname="typed-control-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    target=a.target_dir.resolve() if a.target_dir is not None else out/"ordinary-target"
    if a.target_dir is not None and target.exists():raise RuntimeError("explicit scratch target must be fresh")
    env=dict(os.environ,CARGO_TARGET_DIR=str(target),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=c,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=c,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["typed-control-consumer","igata-guest"]:raise RuntimeError("ordinary dependency graph expanded")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=c,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
    print(r.stdout,end="");(out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree)
    actual={name:int(n) for name,n in re.findall(r"(?m)^([A-Za-z_][A-Za-z0-9_]*): (\d+) ordinary control result/fuel/state cases pass$",r.stdout)}
    if actual!=expected or f"typed control ordinary: {total} cases pass" not in r.stdout:raise RuntimeError("ordinary control coverage mismatch")
    check();put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":total,"ordinary_tree_packages":names,
       "ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),
       "ordinary_generated_hashes":e["ordinary_generated_hashes"],
       "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
       "fresh_explicit_scratch_target":a.target_dir is not None,
       "consumer_manifest_sha256":sha(c/"Cargo.toml"),"consumer_lock_sha256":sha(c/"Cargo.lock"),"consumer_source_sha256":sha(c/"src/main.rs")})
if __name__=="__main__":main()
