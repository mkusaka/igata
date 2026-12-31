#!/usr/bin/env python3
"""Normal typed native API regressions for the exact proved stateful guest."""
from __future__ import annotations
import argparse,json,os,pathlib,re,subprocess,sys
sys.dont_write_bytecode=True
from verify_chain import HERE,digest
from typed_store_wasm import decode
from verify_typed_store import bindings
from verify_typed_scalar import put

def sha(p):return digest(p.read_bytes())
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=pathlib.Path);p.add_argument("--cargo",default="cargo")
    p.add_argument("--target-dir",type=pathlib.Path,help="fresh optional ordinary scratch target")
    a=p.parse_args();out=a.output.resolve();guest=out/"guest"
    e=json.loads((out/"evidence.json").read_text())
    if e["status"]!="verified_named_typed_store_artifact":raise RuntimeError("stateful artifact not verified")
    if sha(out/"input.wasm")!=e["input_sha256"] or sha(out/"decoded.json")!=e["decoded_sha256"]:
        raise RuntimeError("source identity mismatch")
    module=decode((out/"input.wasm").read_bytes())
    if module.record()!=e["module"]:raise RuntimeError("independent source declaration differs")
    if module.memory_min is not None and module.memory_min>4:
        raise RuntimeError("ordinary finite allocation bound exceeded; dispatch proof still separate")
    def check():
        if any(sha(guest/n)!=h for n,h in e["ordinary_generated_hashes"].items()):raise RuntimeError("ordinary actual guest differs")
    check();bound=bindings((guest/"src/lib.rs").read_text(),(guest/"src/part0.rs").read_text(),module)
    if len(e["functions"])!=len(module.functions):raise RuntimeError("function proof registry differs")
    for f,row in zip(module.functions,e["functions"]):
        if any(row[k]!=v for k,v in f.record().items()):raise RuntimeError("decoded stateful function differs")
        (_,body),func,target,wrapper=bound[f.index]
        if (row["dispatcher_index"]!=target or row["func_entry"]!=func or row["actual_dispatch_sha256"]!=digest(body.encode()) or
            row["typed_export_wrapper_sha256"]!=wrapper):raise RuntimeError("actual stateful dispatch/wrapper differs")
        proof=e["dispatchers"][str(target)]
        for name,h in proof["candidates"].items():
            if sha(out/f"f{target}"/(name+".rs"))!=h:raise RuntimeError("actual proof candidate changed")
        r=proof["results"];bad=set(r)-{"positive"}
        if bad!=({"wrong_store","wrong_fuel"} if module.kind=="memory_roundtrip" else {"wrong_global","wrong_fuel"}) or r["positive"]["exit"]!=0 or r["positive"]["errors"]!=0 or any(
            r[n]["exit"]!=1 or r[n]["errors"]!=1 or r[n]["verified"]!=r["positive"]["verified"]-1 or not r[n]["expected_diagnostic"] for n in bad):
            raise RuntimeError("stateful proof gate incomplete")
    # Finite native typed-export execution, including actual decoded
    # initial declaration, is separate from the per-dispatch theorem.
    expected={};lines=[]
    if module.kind=="memory_roundtrip":
        page_len=module.memory_min*65536
        addresses=[0,1,12,max(0,page_len-5),max(0,page_len-4),max(0,page_len-3),-1,-2147483648]
        template=(HERE/"memory_consumer.rs").read_text()
        _,sep,body=template.partition("fn main() {")
        if not sep:raise RuntimeError("ordinary memory reference unavailable")
        # Remove only reference function closing brace, and replace the
        # list/function/name with independently decoded fields.
        body=body.rsplit("}",1)[0]
        for f in module.functions:
            source=body.replace("[0, 1, 12, 65531, 65532, 65533, -1, i32::MIN]",str(addresses))
            source=source.replace("vm.export_memory_roundtrip(",f"vm.export_{f.export}(")
            source=source.replace("let mut vm = Instance::new((), Limits::default()).unwrap();",
                f"let mut vm = Instance::new((), Limits::default()).unwrap();\n                assert_eq!(vm.rt.memory.len(), {page_len});\n                let high=vm.rt.high_globals.clone();")
            source=source.replace("assert_eq!(vm.rt.globals, before_globals);",
                                  "assert_eq!(vm.rt.globals, before_globals);\n                assert_eq!(vm.rt.high_globals,high);")
            source=source.replace("memory_roundtrip: {cases} ordinary typed value/state/trap/fuel cases pass",
                                  f"{f.export}: {{cases}} ordinary stateful cases pass")
            lines.append("{"+source+"\n total+=cases; }")
            expected[f.export]=384
    else:
        initial=module.global_initial_i32
        template=(HERE/"global_consumer.rs").read_text();_,sep,body=template.partition("fn main() {")
        if not sep:raise RuntimeError("ordinary global reference unavailable")
        body=body.rsplit("}",1)[0]
        for f in module.functions:
            source=body.replace("assert_eq!(vm.rt.globals[0], 3);",f"assert_eq!(vm.rt.globals[0] as u32, {initial}u32);\n            let initial_raw=vm.rt.globals[0];")
            source=source.replace("if fuel < 3 { 3 } else","if fuel < 3 { initial_raw } else")
            source=source.replace("vm.export_global_roundtrip(",f"vm.export_{f.export}(")
            source=source.replace("println!(\"global_roundtrip: 36 ordinary typed value/state/fuel cases pass\");",
                                  f'println!("{f.export}: 36 ordinary stateful cases pass");')
            lines.append("{"+source+"\n total+=36; }");expected[f.export]=36
    count=sum(expected.values())
    code="#![forbid(unsafe_code)]\nuse igata_guest::{Instance, Limits, Trap};\nfn main() { let mut total=0usize;\n"+"\n".join(lines)+f'\nassert_eq!(total,{count});println!("typed store ordinary: {{total}} cases pass");\n}}\n'
    consumer=out/"ordinary-consumer";(consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"src/main.rs").write_text(code)
    (consumer/"Cargo.toml").write_text('[package]\nname="typed-store-consumer"\nversion="0.1.0"\nedition="2024"\n[dependencies]\nigata-guest={path="../guest"}\n')
    target=a.target_dir.resolve() if a.target_dir is not None else out/"ordinary-target"
    if a.target_dir is not None and target.exists():raise RuntimeError("explicit scratch target not fresh")
    env=dict(os.environ,CARGO_TARGET_DIR=str(target),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    subprocess.run([a.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    tree=subprocess.check_output([a.cargo,"tree","--locked","--offline","--prefix","none"],cwd=consumer,env=env,text=True)
    names=[l.split()[0] for l in tree.splitlines() if l.strip()]
    if names!=["typed-store-consumer","igata-guest"]:raise RuntimeError("ordinary stateful dependency expanded")
    r=subprocess.run([a.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=True)
    print(r.stdout,end="");(out/"ordinary-run.log").write_text(r.stdout);(out/"ordinary-tree.log").write_text(tree)
    actual={name:int(n) for name,n in re.findall(r"(?m)^([A-Za-z_][A-Za-z0-9_]*): (\d+) ordinary stateful cases pass$",r.stdout)}
    if actual!=expected or f"typed store ordinary: {count} cases pass" not in r.stdout:raise RuntimeError("ordinary stateful coverage mismatch")
    check();put(out/"ordinary-evidence.json",{"exit":0,"cases":actual,"total_cases":count,"ordinary_tree_packages":names,
       "ordinary_log_sha256":digest(r.stdout.encode()),"ordinary_tree_sha256":digest(tree.encode()),
       "ordinary_generated_hashes":e["ordinary_generated_hashes"],"decoded_initial_declaration_native_checked":True,
       "cargo_version":subprocess.check_output([a.cargo,"--version"],env=env,text=True).strip(),
       "consumer_manifest_sha256":sha(consumer/"Cargo.toml"),"consumer_lock_sha256":sha(consumer/"Cargo.lock"),
       "consumer_source_sha256":sha(consumer/"src/main.rs")})
if __name__=="__main__":main()
