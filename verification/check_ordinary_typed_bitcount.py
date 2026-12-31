#!/usr/bin/env python3
"""Run named actual bitcount proof artifacts with normal locked Cargo only."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_bitcount_wasm import decode
from verify_typed_bitcount import bindings
from verify_bitcounts import FILES,OPS
from check_ordinary_bitcounts import VALUES
from verify_chain import digest
from verify_typed_scalar import put

def sha(p):return digest(p.read_bytes())
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo");a=p.parse_args()
    out=a.output.resolve();guest=out/"guest";e=json.loads((out/"evidence.json").read_text());functions=decode((out/"input.wasm").read_bytes())
    if e["status"]!="verified_named_typed_bitcount_artifact" or sha(out/"decoded.json")!=e["decoded_sha256"]:raise RuntimeError("named bitcount proof gate absent")
    if [f.record() for f in functions]!=[{k:r[k] for k in f.record()} for f,r in zip(functions,e["functions"])] or len(functions)!=len(e["functions"]):raise RuntimeError("decoded proof manifest differs")
    def check():
        if sha(out/"input.wasm")!=e["input_sha256"] or any(sha(guest/n)!=e["ordinary_generated_hashes"][n] for n in FILES):raise RuntimeError("named ordinary bitcount artifact changed")
    check();bound=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),functions)
    for f,r in zip(functions,e["functions"]):
        d,target,row,w=bound[f.index]
        if (target,row,w,digest(d[1].encode()))!=(r["dispatcher_index"],r["func_entry"],r["typed_wrapper_sha256"],r["actual_dispatch_sha256"]):raise RuntimeError("actual typed bitcount mapping changed")
    if set(e["dispatchers"])!=set(str(x[1]) for x in bound.values()):raise RuntimeError("dispatcher proof coverage differs")
    for target,r in e["dispatchers"].items():
        for n,h in r["candidates"].items():
            if sha(out/f"f{target}"/(n+".rs"))!=h:raise RuntimeError("proof candidate altered")
        p=r["results"]["positive"]
        if p["exit"]!=0 or p["errors"]!=0 or any(r["results"][n]["exit"]!=1 or r["results"][n]["errors"]!=1 or r["results"][n]["verified"]!=p["verified"]-1 for n in ("wrong_value","wrong_fuel")):raise RuntimeError("proof result/negative gate incomplete")
    code='''#![forbid(unsafe_code)]
use igata_guest::{Instance,Limits,Trap};
fn expected(raw:u64,width:u32,kind:u8)->u64 {
    let mut count=0;
    for k in 0..width {
        let i=if kind==0 {width-1-k}else{k};let bit=(raw>>i)&1;
        if kind==2 {count+=bit;} else if bit==0 {count+=1;} else {break;}
    }
    count
}
fn main(){let mut total=0usize;
'''
    code+=f'let values:[u64;{len(VALUES)}]=['+','.join(str(x)+'u64' for x in VALUES)+'];\n'
    body='''{let mut cases=0usize;
for raw in values {for fuel in [0u64,1,2,3,4,100] {for typed in [false,true] {
let mut vm=Instance::new((),Limits::default()).unwrap();vm.rt.limits.fuel=fuel;
let mem=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
let actual=if typed {vm.export_@NAME@(raw as i@BITS@).map(|v|vec![v as u64])}else{vm.invoke("@NAME@",&[raw])};
if fuel<3 {
 assert_eq!(actual,Err(Trap::FuelExhausted));assert_eq!(vm.rt.limits.fuel,if fuel<2{fuel}else{0});
}else{assert_eq!(actual,Ok(vec![expected(raw,@BITS@,@KIND@)]));assert_eq!(vm.rt.limits.fuel,fuel-3);}
assert_eq!(vm.rt.memory,mem);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);cases+=1;
}}}
assert_eq!(cases,@COUNT@);println!("typed bitcount @NAME@: {cases} ordinary actual cases pass");total+=cases;
}
'''
    count=len(VALUES)*6*2;expected={}
    for f in functions:
        w,op,_=OPS[f.canonical_op];s=body
        for k,v in {"@NAME@":f.export,"@BITS@":str(w),"@KIND@":str(("clz","ctz","popcnt").index(op)),"@COUNT@":str(count)}.items():s=s.replace(k,v)
        code+=s;expected[f.export]=count
    n=sum(expected.values());code+=f'assert_eq!(total,{n});println!("typed bitcount ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code);(consumer/"Cargo.toml").write_text('[package]\nname="typed-bitcount-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0",CARGO_NET_OFFLINE="true")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["typed-bitcount-consumer","igata-guest"]:raise RuntimeError("ordinary dependency isolation failed")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    (out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree);print(r.stdout,end="")
    if r.returncode!=0:raise RuntimeError("native named bitcount execution failed")
    actual={name:int(c) for name,c in re.findall(r"(?m)^typed bitcount ([A-Za-z_][A-Za-z0-9_]*): (\d+) ordinary actual cases pass$",r.stdout)}
    if actual!=expected or f"typed bitcount ordinary: {n} cases pass" not in r.stdout:raise RuntimeError("named bitcount native coverage differs")
    check();put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":n,"ordinary_tree_packages":names,"raw_and_typed_native_apis":True,
        "ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),"ordinary_generated_hashes":e["ordinary_generated_hashes"],
        "input_sha256":e["input_sha256"],"decoded_sha256":e["decoded_sha256"],"cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
        "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),"consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
