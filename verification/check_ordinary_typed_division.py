#!/usr/bin/env python3
"""Normal Cargo-only raw and typed consumers of the identical verified artifact."""
import argparse,json,os,pathlib,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import digest
from verify_typed_scalar import put
from typed_division_wasm import decode
HERE=pathlib.Path(__file__).resolve().parent
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo");a=p.parse_args();o=a.output.resolve();e=json.loads((o/"evidence.json").read_text());guest=o/"guest"
    if e["status"]!="verified_named_typed_division_artifact":raise RuntimeError("exact verified division artifact required")
    fns=decode((o/"input.wasm").read_bytes())
    if [f.record() for f in fns]!=[{k:r[k] for k in f.record()} for f,r in zip(fns,e["functions"])] or len(fns)!=len(e["functions"]):raise RuntimeError("ordinary division source differs")
    def check():
        if digest((o/"input.wasm").read_bytes())!=e["input_sha256"] or any(digest((guest/n).read_bytes())!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("ordinary division artifact differs")
    check()
    c=o/"ordinary-consumer";(c/"src").mkdir(parents=True,exist_ok=False)
    (c/"Cargo.toml").write_text('[package]\nname="typed-division-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    template=(HERE/"division_consumer.rs.in").read_text()
    # Exact existing independent Rust arithmetic oracle, changing only its op
    # parameter. Both raw/typed APIs compared to this oracle.
    start=template.index("fn expected(");end=template.index("fn main()")
    oracle=template[start:end].replace("fn expected(a:u64,b:u64)","fn expected(op:&str,a:u64,b:u64)").replace("match OP {","match op {")
    if "OP" in oracle:raise RuntimeError("unfamiliar division independent oracle")
    src='#![forbid(unsafe_code)]\nuse igata_guest::{Instance,Limits,Trap};\n'+oracle+'''
fn want(op:&str,a:u64,b:u64,fuel:u64)->(Result<Vec<u64>,Trap>,u64){
    if fuel<3 {return (Err(Trap::FuelExhausted),fuel);}
    match expected(op,a,b){
        Err(t)=>(Err(t),fuel-3),
        Ok(_) if fuel==3=>(Err(Trap::FuelExhausted),0),
        Ok(v)=>(Ok(vec![v]),fuel-4),
    }
}
fn main(){
    let values=[0,1,2,3,0x7fff_ffff,0x8000_0000,0xffff_ffff,0x1_0000_0000,
        0xffff_ffff_0000_0000,0x7fff_ffff_ffff_ffff,0x8000_0000_0000_0000,u64::MAX];
    let mut total=0;
'''
    for f in fns:
        bits=f.input_bits;cast="v as u32 as u64" if bits==32 else "v as u64"
        src+=f'''{{
    let mut cases=0;
    for a in values {{ for b in values {{ for fuel in 0u64..=5 {{
        let (want,remaining)=want("{f.canonical_op}",a,b,fuel);
        let mut vm=Instance::new((),Limits::default()).unwrap(); vm.rt.limits.fuel=fuel;
        let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();
        let raw=vm.invoke("{f.export}",&[a,b]);
        assert_eq!(raw,want);assert_eq!(vm.rt.limits.fuel,remaining);assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);cases+=1;
        let mut vm=Instance::new((),Limits::default()).unwrap();vm.rt.limits.fuel=fuel;
        let memory=vm.rt.memory.clone();let globals=vm.rt.globals.clone();
        let typed=vm.export_{f.export}(a as i{bits},b as i{bits}).map(|v|vec![{cast}]);
        assert_eq!(typed,want);assert_eq!(vm.rt.limits.fuel,remaining);assert_eq!(vm.rt.memory,memory);assert_eq!(vm.rt.globals,globals);cases+=1;
    }}}}}}
    assert_eq!(cases,1728);
    println!("DIVISION {f.export} {f.canonical_op} {{cases}}");total+=cases;
}}
'''
    src+=f'assert_eq!(total,{1728*len(fns)});println!("TOTAL {{total}}");\n}}\n'
    (c/"src/main.rs").write_text(src)
    env=dict(os.environ,CARGO_TARGET_DIR=str(o/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=c,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--edges","normal","--prefix","none"],cwd=c,env=env,text=True)
    packages=[x.split()[0] for x in tree.splitlines() if x.strip()]
    if packages!=["typed-division-consumer","igata-guest"]:raise RuntimeError("ordinary proof dependency graph differs")
    (o/"ordinary-tree.log").write_text(tree)
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=c,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
    (o/"ordinary-run.log").write_text(r.stdout);print(r.stdout,end="")
    expected=[f"DIVISION {f.export} {f.canonical_op} 1728" for f in fns]+[f"TOTAL {1728*len(fns)}"]
    if r.stdout.splitlines()!=expected:raise RuntimeError("ordinary exact division result summary missing")
    check();put(o/"ordinary-evidence.json",{"exit":0,"cases":{f.export:1728 for f in fns},"total_cases":1728*len(fns),"ordinary_tree_packages":packages,"ordinary_tree_sha256":digest(tree.encode()),"ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_generated_hashes":e["ordinary_generated_hashes"],"consumer_manifest_sha256":digest((c/"Cargo.toml").read_bytes()),"consumer_lock_sha256":digest((c/"Cargo.lock").read_bytes()),"consumer_source_sha256":digest((c/"src/main.rs").read_bytes()),"cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip()})
if __name__=="__main__":main()
