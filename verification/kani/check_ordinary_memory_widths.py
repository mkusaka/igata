#!/usr/bin/env python3
"""Run ordinary real generated memory-width guest, independent of Kani."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from memory_widths import OPS,binding,digest
from signed_rem import write_json

def sha(p):return digest(p.read_bytes())
def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("output",type=pathlib.Path);ap.add_argument("--cargo",default="cargo")
    a=ap.parse_args();out=a.output.resolve();guest=out/"guest"
    e=json.loads((out/"generation.json").read_text())
    if e["status"]!="prepared_not_verified" or set(e["operators"])!=set(e["selected_operators"]):
        raise RuntimeError("expected complete memory-width preparation; Kani status is separate")
    if sha(out/"memory.wat")!=e["source"]["wat_sha256"]:raise RuntimeError("input artifact differs")
    def check():
        if any(sha(guest/n)!=h for n,h in e["source"]["ordinary_generated_hashes"].items()):
            raise RuntimeError("ordinary generated artifact differs")
    check();lib=(guest/"src/lib.rs").read_text();part=(guest/"src/part0.rs").read_text()
    code="""#![forbid(unsafe_code)]
use igata_guest::{Instance,Limits,Trap};
fn main() {
let mut total=0usize;
let values=[0u64,1,0x7f,0x80,0xff,0x7fff,0x8000,0xffff,
  0x7fff_ffff,0x8000_0000,0xffff_ffff,0x8000_0000_0000_0000,u64::MAX,0x0123_4567_89ab_cdef];
"""
    body="""
{
let width=@WIDTH@usize;
let load_mask=@LOAD_MASK@u64;
let target_mask=@TARGET_MASK@u64;
let sign=@SIGN@u64;
let mut cases=0usize;
for address in [0u32,1,12,(65535-width) as u32,(65536-width) as u32,
                (65537-width) as u32,u32::MAX,0x8000_0000] {
for raw in values {for fuel in [0u64,4,5,6,7,100] {for typed in [false,true] {
let mut vm=Instance::new((),Limits::default()).unwrap();
assert_eq!(vm.rt.memory.len(),65536);
for (i,b) in [(0usize,0xa5u8),(1,0x5a),(11,0x7f),(12,0x80),(31,0x42),(65520,0x81),(65535,0xfe)] {
    vm.rt.memory[i]=b;
}
vm.rt.limits.fuel=fuel;
let mut memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
let actual=if typed {vm.export_@OP@(address as i32,raw as i@BITS@).map(|v|vec![@CONVERT@])}
           else {vm.invoke("@OP@",&[address as u64,raw])};
let expected_word=raw & load_mask;
let word=if @SIGNED@ && expected_word & sign!=0 {expected_word | (target_mask ^ load_mask)} else {expected_word};
if fuel<5 {
    assert_eq!(actual,Err(Trap::FuelExhausted));assert_eq!(vm.rt.limits.fuel,fuel);
} else if address as u64>(65536-width) as u64 {
    assert_eq!(actual,Err(Trap::MemoryOutOfBounds));assert_eq!(vm.rt.limits.fuel,fuel-5);
} else {
    let pos=address as usize;
    for i in 0..width {memory[pos+i]=(raw>>(8*i)) as u8;}
    if fuel==5 {assert_eq!(actual,Err(Trap::FuelExhausted));assert_eq!(vm.rt.limits.fuel,0);}
    else {assert_eq!(actual,Ok(vec![word]));assert_eq!(vm.rt.limits.fuel,fuel-6);}
}
assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);
cases+=1;
}}}}
assert_eq!(cases,1344);println!("memory @OP@: {cases} ordinary native cases pass");total+=cases;
}
"""
    expected={}
    for index,(name,(width,bits,sign,store,load)) in enumerate(OPS.items()):
        if name not in e["operators"]:continue
        row=e["operators"][name];disp,wrapper=binding(lib,part,name,index,bits)
        if row["index"]!=index or row["dispatcher_sha256"]!=digest(disp.encode()) or row["wrapper_sha256"]!=wrapper:
            raise RuntimeError("ordinary actual dispatch/wrapper differs")
        if [row["width_bytes"],row["target_bits"],row["signed"],row["store_opcode"],row["load_opcode"]]!=[width,bits,sign,store,load]:
            raise RuntimeError("ordinary independent registry mismatch")
        for fn,h in row["candidates"].items():
            if sha(out/name/fn)!=h:raise RuntimeError("candidate source differs")
        c=body
        for mark,val in {"@WIDTH@":str(width),"@LOAD_MASK@":str(2**(8*width)-1),"@TARGET_MASK@":str(2**bits-1),
            "@SIGN@":str(2**(8*width-1)),"@OP@":name,"@BITS@":str(bits),"@CONVERT@":"v as u32 as u64" if bits==32 else "v as u64",
            "@SIGNED@":str(sign).lower()}.items():c=c.replace(mark,val)
        code+=c;expected[name]=1344
    count=sum(expected.values());code+=f'assert_eq!(total,{count});println!("memory width ordinary actual: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-guest-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="memory-width-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-guest-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["memory-width-consumer","igata-guest"]:raise RuntimeError("ordinary dependency isolation differs")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(r.stdout,end="");(out/"ordinary-guest-run.log").write_text(r.stdout);(out/"ordinary-guest-tree.log").write_text(tree)
    if r.returncode!=0:raise RuntimeError("actual guest ordinary failed")
    actual={n:int(count) for n,count in re.findall(r"(?m)^memory ([a-z0-9_]+): (\d+) ordinary native cases pass$",r.stdout)}
    if actual!=expected or f"memory width ordinary actual: {count} cases pass" not in r.stdout:
        raise RuntimeError("actual ordinary coverage mismatch")
    check()
    write_json(out/"ordinary-guest-evidence.json",{"status":"ordinary_actual_passed","exit":0,"cases":actual,"total_cases":count,
       "memory_bytes":65536,"raw_and_typed_native_apis":True,"ordinary_tree_packages":names,"symbolic_kani_status":"not established by this checker",
       "ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),
       "ordinary_generated_hashes":e["source"]["ordinary_generated_hashes"],
       "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
       "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),
       "consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
