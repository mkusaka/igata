#!/usr/bin/env python3
"""Execute the exact generated bit-count guest with ordinary locked Cargo."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_bitcounts import OPS,FILES,bindings,digest
from verify_typed_scalar import put
BASE=[0,1,2**64-1,0x5555555555555555,0xaaaaaaaaaaaaaaaa,0x8000000080000000,0x0123456789abcdef,0xfedcba9876543210,0x0000000100000000]
VALUES=sorted(set(BASE+[(1<<i) for i in range(64)]+[((2**64-1)^(1<<i)) for i in range(64)]))

def sha(p):return digest(p.read_bytes())

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo");a=p.parse_args()
    out=a.output.resolve();guest=out/"guest";e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_actual_bitcounts" or set(e["operators"])!=set(OPS):raise RuntimeError("all six actual bitcount dispatcher proofs required")
    def check():
        if sha(out/"input.wat")!=e["input_wat_sha256"] or any(sha(guest/n)!=e["ordinary_generated_hashes"][n] for n in FILES):raise RuntimeError("actual generated bitcount identity differs")
    check();bound=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text())
    for name,(i,func,w,d) in bound.items():
        r=e["operators"][name]
        if (i,func,w,digest(d[1].encode()))!=(r["index"],r["func"],r["typed_wrapper_sha256"],r["actual_dispatch_sha256"]):raise RuntimeError("ordinary binding differs from actual proof")
    code='''#![forbid(unsafe_code)]
use igata_guest::{Instance,Limits,Trap};
// Independent bit-by-bit oracle; deliberately does not call Rust bitcount intrinsics.
fn expected(raw:u64,width:u32,kind:u8)->u64 {
    let mut count=0;
    for k in 0..width {
        let i=if kind==0 {width-1-k}else{k};
        let bit=(raw>>i)&1;
        if kind==2 { count+=bit; } else if bit==0 {count+=1;} else {break;}
    }
    count
}
fn main(){let mut total=0usize;
'''
    code+=f'let values:[u64;{len(VALUES)}]=['+','.join(str(x)+'u64' for x in VALUES)+'];\n'
    body='''{let mut cases=0usize;
for raw in values {for fuel in [0u64,1,2,3,4,100] {for typed in [false,true] {
    let mut vm=Instance::new((),Limits::default()).unwrap(); vm.rt.limits.fuel=fuel;
    let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
    let result=if typed {vm.export_@NAME@(raw as i@BITS@).map(|v|vec![v as u64])}else{vm.invoke("@NAME@",&[raw])};
    if fuel<3 {
        assert_eq!(result,Err(Trap::FuelExhausted),"@NAME@ raw={raw} typed={typed} fuel={fuel}");
        assert_eq!(vm.rt.limits.fuel,if fuel<2{fuel}else{0});
    } else {
        assert_eq!(result,Ok(vec![expected(raw,@BITS@,@KIND@)]),"@NAME@ raw={raw} typed={typed} fuel={fuel}");
        assert_eq!(vm.rt.limits.fuel,fuel-3);
    }
    assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);cases+=1;
}}}
assert_eq!(cases,@COUNT@);println!("integer bitcount @NAME@: {cases} ordinary cases pass");total+=cases;
}
'''
    expected={};count=len(VALUES)*6*2
    for name,(w,op,_) in OPS.items():
        s=body
        for k,v in {"@NAME@":name,"@BITS@":str(w),"@KIND@":str(("clz","ctz","popcnt").index(op)),"@COUNT@":str(count)}.items():s=s.replace(k,v)
        code+=s;expected[name]=count
    total=sum(expected.values());code+=f'assert_eq!(total,{total});println!("integer bitcount ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code);(consumer/"Cargo.toml").write_text('[package]\nname="bitcount-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0",CARGO_NET_OFFLINE="true")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["bitcount-consumer","igata-guest"]:raise RuntimeError("ordinary graph includes unexpected dependency")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    (out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree);print(r.stdout,end="")
    if r.returncode!=0:raise RuntimeError("ordinary native bitcount execution failed")
    actual={n:int(c) for n,c in re.findall(r"(?m)^integer bitcount ([a-z0-9_]+): (\d+) ordinary cases pass$",r.stdout)}
    if actual!=expected or f"integer bitcount ordinary: {total} cases pass" not in r.stdout:raise RuntimeError("ordinary bitcount coverage changed")
    check();put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":total,"test_values":VALUES,"raw_and_typed_native_apis":True,
        "ordinary_tree_packages":names,"ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),"ordinary_generated_hashes":e["ordinary_generated_hashes"],
        "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),"consumer_manifest_sha256":sha(consumer/"Cargo.toml"),
        "consumer_lock_sha256":sha(consumer/"Cargo.lock"),"consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
