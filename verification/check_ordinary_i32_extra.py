#!/usr/bin/env python3
"""Run ordinary Rust consumers on the exact seven remaining i32 artifacts."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_i32_extra import OPS,binding,digest
from verify_typed_scalar import put

def sha(p):return digest(p.read_bytes())

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo")
    a=p.parse_args();out=a.output.resolve();guest=out/"guest"
    e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_remaining_i32_nontrapping" or set(e["operators"])!=set(OPS):
        raise RuntimeError("actual proof gate incomplete")
    if sha(out/"input.wat")!=e["input_wat_sha256"]:raise RuntimeError("source artifact changed")
    def check():
        if any(sha(guest/n)!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("generated artifact changed")
    check()
    lib=(guest/"src/lib.rs").read_text();part=(guest/"src/part0.rs").read_text()
    for index,op in enumerate(OPS):
        row=e["operators"][op];disp,leaf,export,func,wrapper=binding(lib,part,op,index)
        if row["index"]!=index or row["shape"]!=OPS[op][2] or row["actual_dispatch_sha256"]!=digest(disp[1].encode()) or row["actual_leaf_sha256"]!=(None if leaf is None else digest(leaf[1].encode())) or row["export"]!=export or row["func"]!=func or row["typed_wrapper_sha256"]!=wrapper:
            raise RuntimeError("ordinary generated binding differs")
        for name,h in row["candidates"].items():
            if sha(out/op/(name+".rs"))!=h:raise RuntimeError("proof candidate changed")
        r=row["results"]
        if set(r)!={"positive","wrong_value","wrong_fuel"} or r["positive"]["exit"]!=0 or r["positive"]["errors"]!=0 or any(
            r[n]["exit"]!=1 or r[n]["errors"]!=1 or r[n]["verified"]!=r["positive"]["verified"]-1 or not r[n]["expected_diagnostic"] for n in set(r)-{"positive"}):
            raise RuntimeError("actual i32 proof gate incomplete")
    native={
       "sub":"a.wrapping_sub(b)", "or":"a | b", "xor":"a ^ b", "rotr":"a.rotate_right(b)",
       "shl":"a.wrapping_shl(b)", "shr_u":"a.wrapping_shr(b)", "shr_s":"(a as i32).wrapping_shr(b) as u32",
    }
    code="""#![forbid(unsafe_code)]
use igata_guest::{Instance,Limits,Trap};
fn main(){
let mut total=0usize;
let values=[0u64,1,31,32,33,63,64,127,0x7fff_ffff,0x8000_0000,0xffff_ffff,
            0x1_0000_0000,0x8000_0000_0000_0000,u64::MAX,0x1234_5678,0xdead_beef];
"""
    counts={}
    body="""
{
let mut cases=0usize;
for left in values {for right in values {for fuel in 0u64..=5 {
let a=left as u32;let b=right as u32;
let expected=@EXPECTED@;
for typed in [false,true] {
let mut vm=Instance::new((),Limits::default()).unwrap();
vm.rt.limits.fuel=fuel;
let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
let actual=if typed {vm.export_@OP@(a as i32,b as i32).map(|v|vec![v as u32 as u64])}
           else {vm.invoke("@OP@",&[left,right])};
if fuel>=4 {assert_eq!(actual,Ok(vec![expected as u64]));assert_eq!(vm.rt.limits.fuel,fuel-4);}
else {assert_eq!(actual,Err(Trap::FuelExhausted));assert_eq!(vm.rt.limits.fuel,if fuel<3{fuel}else{0});}
assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);
cases+=1;
}
}}}
assert_eq!(cases,3072);println!("i32 @OP@: {cases} ordinary result/fuel/state cases pass");total+=cases;
}
"""
    for op in OPS:
        code+=body.replace("@OP@",op).replace("@EXPECTED@",native[op]);counts[op]=3072
    total=sum(counts.values());code+=f'assert_eq!(total,{total});println!("i32 remaining ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="i32-extra-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["i32-extra-consumer","igata-guest"]:raise RuntimeError("proof dependencies leaked into ordinary consumer")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(r.stdout,end="");(out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree)
    if r.returncode!=0:raise RuntimeError("ordinary execution failed")
    actual={name:int(n) for name,n in re.findall(r"(?m)^i32 ([a-z_]+): (\d+) ordinary result/fuel/state cases pass$",r.stdout)}
    if actual!=counts or f"i32 remaining ordinary: {total} cases pass" not in r.stdout:raise RuntimeError("ordinary coverage differs")
    check()
    put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":total,"ordinary_tree_packages":names,
       "ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),
       "ordinary_generated_hashes":e["ordinary_generated_hashes"],"raw_and_typed_native_apis":True,
       "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
       "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),
       "consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
