#!/usr/bin/env python3
"""Check two native invocations of the same ordinary guest named by a sidecar.

Finite ordinary results do not prove native Instance::invoke refinement.
No Verus dependency, metadata link, or proof annotation is added to Cargo.
"""
from __future__ import annotations
import argparse,json,os,pathlib,subprocess,sys
sys.dont_write_bytecode=True
from consume_typed_scalar_sidecar import check_identity,sha
from verify_chain import HERE,digest
from verify_typed_scalar import put

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("artifact",type=pathlib.Path)
    p.add_argument("sidecar_result",type=pathlib.Path)
    p.add_argument("--cargo",default="cargo")
    a=p.parse_args();artifact=a.artifact.resolve();out=a.sidecar_result.resolve()
    receipt=json.loads((out/"evidence.json").read_text())
    if receipt["status"]!="verified_typed_scalar_sidecar_reuse":raise RuntimeError("sidecar proof incomplete")
    pin=receipt["pinned_identity_sha256"];guest=artifact/"guest";wasm=artifact/"input.wasm"
    identity=check_identity(out/"sidecar",pin,guest,wasm)
    downstream=receipt["source_free_downstream"]["results"]
    if set(downstream)!={"positive","wrong_value","wrong_fuel","wrong_frame"} or downstream["positive"]["exit"]!=0 or downstream["positive"]["errors"]!=0 or any(
        downstream[n]["exit"]!=1 or downstream[n]["errors"]!=1 or downstream[n]["verified"]!=downstream["positive"]["verified"]-1
        for n in ("wrong_value","wrong_fuel","wrong_frame")):raise RuntimeError("sidecar reuse proof/negative gate incomplete")
    # The ordinary native consumer is separate from the source-free proof
    # consumer and generated guest: it only depends on the actual guest.
    f=identity["function"];arity=f["arity"];name=f["export"];op=f["canonical_op"];cost=arity+2
    consumer=out/"ordinary-downstream";(consumer/"src").mkdir(parents=True,exist_ok=False)
    helpers,sep,_=(HERE/"compare_convert_consumer.rs.in").read_text().partition("fn main() {")
    if not sep:raise RuntimeError("ordinary reference implementation unavailable")
    if arity==1:
        args="&[a]";second="&[v]";loops="for a in VALUES {";close="}"
        want=f'expected_unary("{op}",a)';want2=f'expected_unary("{op}",v)';count=32
    else:
        suffix=op.split("_",1)[1]
        args="&[a,b]";second="&[v,b]";loops="for a in VALUES { for b in VALUES {";close="}}"
        want=f'expected_binary({f["input_bits"]},"{suffix}",a,b)'
        want2=f'expected_binary({f["input_bits"]},"{suffix}",v,b)';count=512
    source=helpers+f'''
fn main() {{
    let mut cases=0usize;
    {loops}
       for fuel in [{2*cost}u64,{2*cost+1}u64] {{
           let mut vm=Instance::new((),Limits::default()).unwrap();
           vm.rt.limits.fuel=fuel;
           let memory=vm.rt.memory.clone(); let globals=vm.rt.globals.clone();
           let v={want};
           assert_eq!(vm.invoke("{name}",{args}), Ok(vec![v]));
           assert_eq!(vm.rt.limits.fuel,fuel-{cost});
           let want2={want2};
           assert_eq!(vm.invoke("{name}",{second}), Ok(vec![want2]));
           assert_eq!(vm.rt.limits.fuel,fuel-{2*cost});
           assert_eq!(vm.rt.memory,memory); assert_eq!(vm.rt.globals,globals);
           cases+=1;
       }}
    {close}
    assert_eq!(cases,{count});
    println!("named ordinary sidecar counterpart: {{cases}} two-call cases pass");
}}
'''
    (consumer/"src/main.rs").write_text(source)
    relative=os.path.relpath(guest,consumer)
    manifest='[package]\nname="typed-scalar-reuse-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path='+json.dumps(relative)+'}\n'
    (consumer/"Cargo.toml").write_text(manifest)
    env=dict(os.environ,CARGO_TARGET_DIR=str(out/"ordinary-target"),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    packages=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if packages!=["typed-scalar-reuse-consumer","igata-guest"]:
        raise RuntimeError("ordinary sidecar counterpart dependency expanded")
    (out/"ordinary-tree.log").write_text(tree)
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
    print(r.stdout,end="");(out/"ordinary-run.log").write_text(r.stdout)
    if f"named ordinary sidecar counterpart: {count} two-call cases pass" not in r.stdout:
        raise RuntimeError("ordinary counterpart count missing")
    if check_identity(out/"sidecar",pin,guest,wasm)!=identity:raise RuntimeError("bound actual artifact changed")
    result={"exit":0,"selected_function":f,"cases":count,"calls":2*count,
        "ordinary_tree_packages":packages,"pinned_identity_sha256":pin,
        "ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),
        "ordinary_manifest_sha256":sha(consumer/"Cargo.toml"),"ordinary_lock_sha256":sha(consumer/"Cargo.lock"),
        "ordinary_consumer_sha256":sha(consumer/"src/main.rs"),
        "native_Instance_invoke_refinement":"unproved"}
    put(out/"ordinary-evidence.json",result)
if __name__=="__main__":main()
