#!/usr/bin/env python3
"""Run the actual generated reinterpret guest with normal Cargo only."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_float_reinterpret import OPS,bindings,digest
from verify_typed_scalar import put

def sha(p):return digest(p.read_bytes())
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo");a=p.parse_args()
    out=a.output.resolve();guest=out/"guest";e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_actual_float_reinterpret" or set(e["operators"])!=set(OPS):
        raise RuntimeError("missing actual float proof")
    if sha(out/"input.wat")!=e["input_wat_sha256"]:raise RuntimeError("float input identity changed")
    def check():
        if any(sha(guest/n)!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("float emitted source changed")
    check()
    bound=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text())
    for name,(index,func,wrapper,disp) in bound.items():
        row=e["operators"][name]
        if row["index"]!=index or row["func"]!=func or row["typed_wrapper_sha256"]!=wrapper or row["actual_dispatch_sha256"]!=digest(disp[1].encode()):
            raise RuntimeError("ordinary float binding differs")
        if any(sha(out/name/(k+".rs"))!=h for k,h in row["candidates"].items()):raise RuntimeError("float candidate identity differs")
        r=row["results"]
        if set(r)!={"positive","wrong_value","wrong_fuel"} or r["positive"]["exit"]!=0 or r["positive"]["errors"]!=0 or any(
            r[n]["exit"]!=1 or r[n]["errors"]!=1 or r[n]["verified"]!=r["positive"]["verified"]-1 or not r[n]["expected_diagnostic"] for n in set(r)-{"positive"}):
            raise RuntimeError("actual float proof gate incomplete")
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
for raw in bits@BITS@ { for fuel in [0u64,1,2,3,4,100] {for typed in [false,true]{
    let mut vm=Instance::new((),Limits::default()).unwrap();vm.rt.limits.fuel=fuel;
    let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();let high=vm.rt.high_globals.clone();
    let bits=@RAW@;
    let actual=if typed {vm.export_@OP@(@ARG@).map(|v|vec![@RET@])} else {vm.invoke("@OP@",&[raw])};
    if fuel<3 {
        assert_eq!(actual,Err(Trap::FuelExhausted));assert_eq!(vm.rt.limits.fuel,if fuel<2{fuel}else{0});
    } else {
        assert_eq!(actual,Ok(vec![bits]));assert_eq!(vm.rt.limits.fuel,fuel-3);
    }
    assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);assert_eq!(vm.rt.high_globals,high);cases+=1;
}}}
assert_eq!(cases,216);println!("float reinterpret @OP@: {cases} ordinary cases pass");total+=cases;
}
"""
    expected={}
    for op,(bits,src,dst,_) in OPS.items():
        arg=f"{src}::from_bits(raw{' as u32' if bits==32 else ''})" if src.startswith('f') else f"raw as {src}"
        ret="v.to_bits() as u64" if dst.startswith('f') else "v as u32 as u64" if bits==32 else "v as u64"
        s=body
        for k,v in {"@OP@":op,"@BITS@":str(bits),"@RAW@":"raw as u32 as u64" if bits==32 else "raw","@ARG@":arg,"@RET@":ret}.items():s=s.replace(k,v)
        code+=s;expected[op]=216
    total=sum(expected.values());code+=f'assert_eq!(total,{total});println!("float reinterpret ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="float-reinterpret-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["float-reinterpret-consumer","igata-guest"]:raise RuntimeError("ordinary dependencies not isolated")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(r.stdout,end="");(out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree)
    if r.returncode!=0:raise RuntimeError("ordinary float reinterpret execution failed")
    actual={n:int(c) for n,c in re.findall(r"(?m)^float reinterpret ([a-z0-9_]+): (\d+) ordinary cases pass$",r.stdout)}
    if actual!=expected or f"float reinterpret ordinary: {total} cases pass" not in r.stdout:
        raise RuntimeError("ordinary float cases differ")
    check();put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":total,"ordinary_tree_packages":names,
       "raw_and_typed_native_apis":True,"nan_payload_and_signed_zero":True,"ordinary_log_sha256":digest(r.stdout.encode()),
       "ordinary_tree_sha256":digest(tree.encode()),"ordinary_generated_hashes":e["ordinary_generated_hashes"],
       "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
       "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),
       "consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
