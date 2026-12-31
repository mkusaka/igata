#!/usr/bin/env python3
"""Run the real ordinary generated float-sign guest separately from Kani."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from float_sign import OPS,VALUES,binding,digest
from signed_rem import write_json

def sha(p):return digest(p.read_bytes())
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo");a=p.parse_args()
    out=a.output.resolve();guest=out/"guest";e=json.loads((out/"generation.json").read_text())
    if e["status"]!="prepared_not_verified" or set(e["operators"])!=set(e["selected_operators"]):raise RuntimeError("missing exact float sign prepared artifacts")
    if sha(out/"float.wat")!=e["source"]["wat_sha256"]:raise RuntimeError("source identity differs")
    def check():
        if any(sha(guest/n)!=h for n,h in e["source"]["ordinary_generated_hashes"].items()):raise RuntimeError("actual ordinary emitted code differs")
    check();lib=(guest/"src/lib.rs").read_text();part=(guest/"src/part0.rs").read_text()
    code="""#![forbid(unsafe_code)]
use igata_guest::{Instance,Limits,Trap};
fn main() {
let mut total=0usize;
"""
    body="""
{
let values=@VALUES@;
let mask=@MASK@u64;let sign=@SIGN@u64;
let mut cases=0usize;
for a in values {for b in @VALUES_B@ {for fuel in [0u64,1,2,3,4,100] {for typed in [false,true] {
let mut vm=Instance::new((),Limits::default()).unwrap();vm.rt.limits.fuel=fuel;
let mem=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
let actual=if typed {vm.export_@OP@(@TYPED_ARGS@).map(|v|vec![v.to_bits() as u64])}
           else {vm.invoke("@OP@",&[@RAW_ARGS@])};
let word=a&mask;
let expected=@RESULT@;
if fuel<@TOTAL@ {
    assert_eq!(actual,Err(Trap::FuelExhausted));
    assert_eq!(vm.rt.limits.fuel,if fuel<@COST@ {fuel}else{0});
} else {
    assert_eq!(actual,Ok(vec![expected]));assert_eq!(vm.rt.limits.fuel,fuel-@TOTAL@);
}
assert_eq!(vm.rt.memory,mem);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);cases+=1;
}}}}
assert_eq!(cases,@COUNT@);println!("float sign @OP@: {cases} ordinary actual cases pass");total+=cases;
}
"""
    expected={}
    for i,(name,(bits,arity,kind,op,expr)) in enumerate(OPS.items()):
        if name not in e["operators"]:continue
        row=e["operators"][name];d,w=binding(lib,part,name,i)
        if row["index"]!=i or row["actual_dispatch_sha256"]!=digest(d.encode()) or row["typed_wrapper_sha256"]!=w or row["bits"]!=bits or row["arity"]!=arity or row["fixed_opcode"]!=op:
            raise RuntimeError("actual float sign binding differs")
        for n,h in row["candidates"].items():
            if sha(out/name/n)!=h:raise RuntimeError("candidate hash differs")
        count=18*(18 if arity==2 else 1)*6*2;expected[name]=count
        val="["+",".join(str(v)+"u64" for v in VALUES[bits])+"]"
        args=",".join(f"f{bits}::from_bits({x}{' as u32' if bits==32 else ''})" for x in ("a","b")[:arity])
        result="word&!sign" if kind==0 else "word^sign" if kind==1 else "(word&!sign)|(b&sign)"
        s=body
        for mark,v in {"@VALUES@":val,"@MASK@":str(2**bits-1),"@SIGN@":str(2**(bits-1)),"@VALUES_B@":"values" if arity==2 else "[0u64]",
            "@OP@":name,"@TYPED_ARGS@":args,"@RAW_ARGS@":",".join(("a","b")[:arity]),"@RESULT@":result,
            "@TOTAL@":str(arity+2),"@COST@":str(arity+1),"@COUNT@":str(count)}.items():s=s.replace(mark,v)
        code+=s
    count=sum(expected.values());code+=f'assert_eq!(total,{count});println!("float sign actual ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-guest-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="float-sign-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-guest-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["float-sign-consumer","igata-guest"]:raise RuntimeError("ordinary float dependencies not isolated")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(r.stdout,end="");(out/"ordinary-guest-run.log").write_text(r.stdout);(out/"ordinary-guest-tree.log").write_text(tree)
    if r.returncode!=0:raise RuntimeError("ordinary actual float sign failed")
    actual={n:int(c) for n,c in re.findall(r"(?m)^float sign ([a-z0-9_]+): (\d+) ordinary actual cases pass$",r.stdout)}
    if actual!=expected or f"float sign actual ordinary: {count} cases pass" not in r.stdout:raise RuntimeError("actual float sign coverage mismatch")
    check()
    write_json(out/"ordinary-guest-evidence.json",{"status":"ordinary_actual_passed","exit":0,"cases":actual,"total_cases":count,
       "raw_and_typed_native_apis":True,"nan_payload_and_signed_zero":True,"ordinary_tree_packages":names,
       "symbolic_kani_status":"not established by ordinary checker","ordinary_log_sha256":digest(r.stdout.encode()),
       "ordinary_tree_sha256":digest(tree.encode()),"ordinary_generated_hashes":e["source"]["ordinary_generated_hashes"],
       "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
       "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),"consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
