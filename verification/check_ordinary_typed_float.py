#!/usr/bin/env python3
"""Ordinary native arbitrary named float artifact API smoke, no proof deps."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from typed_float_wasm import decode
from verify_typed_float import bindings
from verify_chain import digest
from verify_typed_scalar import put

def sha(p):return digest(p.read_bytes())
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo");a=p.parse_args()
    out=a.output.resolve();guest=out/"guest";e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_named_typed_float_reinterpret_artifact" or sha(out/"input.wasm")!=e["input_sha256"] or sha(out/"decoded.json")!=e["decoded_sha256"]:
        raise RuntimeError("actual named float proof/identity incomplete")
    functions=decode((out/"input.wasm").read_bytes())
    def check():
        if any(sha(guest/n)!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("ordinary named float artifact differs")
    check();bound=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),functions)
    if len(functions)!=len(e["functions"]) or set(e["dispatchers"])!={str(row[1]) for row in bound.values()}:raise RuntimeError("named float proof registry differs")
    for f,row in zip(functions,e["functions"]):
        d,target,func,wrapper=bound[f.index]
        if any(row[k]!=v for k,v in f.record().items()) or row["dispatcher_index"]!=target or row["func_entry"]!=func or row["typed_wrapper_sha256"]!=wrapper or row["actual_dispatch_sha256"]!=digest(d[1].encode()):
            raise RuntimeError("actual named float binding differs")
        rec=e["dispatchers"][str(target)]
        if rec["canonical_op"]!=f.canonical_op or rec["actual_dispatch_sha256"]!=row["actual_dispatch_sha256"] or set(rec["candidates"])!={"positive","wrong_value","wrong_fuel"}:
            raise RuntimeError("named float dispatcher proof binding differs")
        if any(sha(out/f"f{target}"/(n+".rs"))!=h for n,h in rec["candidates"].items()):raise RuntimeError("named float proof source changed")
        r=rec["results"]
        if set(r)!={"positive","wrong_value","wrong_fuel"} or r["positive"]["exit"]!=0 or r["positive"]["errors"]!=0 or any(
            r[n]["exit"]!=1 or r[n]["errors"]!=1 or r[n]["verified"]!=r["positive"]["verified"]-1 or not r[n]["expected_diagnostic"] for n in set(r)-{"positive"}):
            raise RuntimeError("named float proof gate incomplete")
    code="""#![forbid(unsafe_code)]
use igata_guest::{Instance,Limits,Trap};
fn main() {
let mut total=0usize;
let bits32=[0u64,1,0x7f_ffff,0x80_0000,0x3f80_0000,0x7f80_0000,0xff80_0000,0x8000_0000,
            0x7f80_0001,0xff80_0001,0x7fc0_0001,0xffc1_2345,0x7fff_ffff,0xffff_ffff,
            0x1_0000_0000,0x1_7f80_0001,0x8000_0000_8000_0000,u64::MAX];
let bits64=[0u64,1,0x000f_ffff_ffff_ffff,0x0010_0000_0000_0000,0x3ff0_0000_0000_0000,
            0x7ff0_0000_0000_0000,0xfff0_0000_0000_0000,0x8000_0000_0000_0000,
            0x7ff0_0000_0000_0001,0xfff0_0000_0000_0001,0x7ff8_0000_0000_0001,0xfff8_1234_5678_9abc,
            0x7fff_ffff_ffff_ffff,u64::MAX,0x0123_4567_89ab_cdef,0xfedc_ba98_7654_3210,
            0x8000_0000_0000_0001,0x0010_0000_0000_0001];
"""
    body="""
{
let mut cases=0usize;
for raw in bits@BITS@ {for fuel in [0u64,1,2,3,4,100] {for typed in [false,true] {
let mut vm=Instance::new((),Limits::default()).unwrap();vm.rt.limits.fuel=fuel;
let mem=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
let actual=if typed {vm.export_@NAME@(@ARG@).map(|v|vec![@RET@])} else {vm.invoke("@NAME@",&[raw])};
let bits=@RAW@;
if fuel<3 {
  assert_eq!(actual,Err(Trap::FuelExhausted));assert_eq!(vm.rt.limits.fuel,if fuel<2 {fuel}else{0});
} else {assert_eq!(actual,Ok(vec![bits]));assert_eq!(vm.rt.limits.fuel,fuel-3);}
assert_eq!(vm.rt.memory,mem);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);cases+=1;
}}}
assert_eq!(cases,216);println!("typed float @NAME@: {cases} ordinary actual cases pass");total+=cases;
}
"""
    expected={}
    for f in functions:
        bits=int(f.param_type[1:])
        arg=f"{f.param_type}::from_bits(raw{' as u32' if bits==32 else ''})" if f.param_type.startswith("f") else f"raw as {f.param_type}"
        ret="v.to_bits() as u64" if f.result_type.startswith("f") else "v as u32 as u64" if bits==32 else "v as u64"
        s=body
        for k,v in {"@BITS@":str(bits),"@NAME@":f.export,"@ARG@":arg,"@RET@":ret,"@RAW@":"raw as u32 as u64" if bits==32 else "raw"}.items():s=s.replace(k,v)
        code+=s;expected[f.export]=216
    n=sum(expected.values());code+=f'assert_eq!(total,{n});println!("typed float ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="typed-float-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["typed-float-consumer","igata-guest"]:raise RuntimeError("ordinary named float dependency isolation differs")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(r.stdout,end="");(out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree)
    if r.returncode!=0:raise RuntimeError("ordinary actual named float failed")
    actual={name:int(c) for name,c in re.findall(r"(?m)^typed float ([A-Za-z_][A-Za-z0-9_]*): (\d+) ordinary actual cases pass$",r.stdout)}
    if actual!=expected or f"typed float ordinary: {n} cases pass" not in r.stdout:raise RuntimeError("ordinary named float coverage mismatch")
    check();put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":n,"ordinary_tree_packages":names,
        "raw_and_typed_native_apis":True,"ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),
        "ordinary_generated_hashes":e["ordinary_generated_hashes"],"input_sha256":e["input_sha256"],"decoded_sha256":e["decoded_sha256"],
        "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
        "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),
        "consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
