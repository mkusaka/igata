#!/usr/bin/env python3
"""Prepare exact emitted memory helper/dispatcher Kani harness, with two controls."""
from __future__ import annotations
import argparse
import json
import pathlib
import re
import subprocess
import sys

HERE=pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode=True
sys.path.insert(0,str(HERE.parent))
from verify_chain import ROOT, DISPATCH_SIG, digest, function_parts, replace_once
from verify_control import tick_tail
from verify_memory_helpers import WAT, ADDRESS_SIG, WINDOW_SIG, LOAD_SIG, STORE_SIG
from run import require_result

NEW_METHODS=(
    "fn load_u32_at(memory: &[u8], pos: usize) -> Result<u64, Trap>",
    "fn store_u32_at(memory: &mut [u8], pos: usize, value: u64) -> Result<(), Trap>",
    "pub fn load_u32_from(memory: &[u8], addr: u64, offset: u64) -> Result<u64, Trap>",
    "pub fn store_u32_to(memory: &mut [u8], addr: u64, offset: u64, value: u64) -> Result<(), Trap>",
)
def generate(args):
    output=args.output.resolve()
    output.mkdir(parents=True,exist_ok=False)
    compiler=args.igata_bin.resolve(strict=True)
    wat=output/"memory.wat";wat.write_bytes(WAT);guest=output/"guest"
    subprocess.run([str(compiler),"compile",str(wat),"-o",str(guest)],check=True,timeout=120)
    paths={name:guest/name for name in ("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")}
    data={name:p.read_bytes() for name,p in paths.items()}
    runtime=data["src/runtime.rs"].decode()
    part=data["src/part0.rs"].decode()
    if data["src/lib.rs"].count(b"pub const WIDE:bool=false;")!=1:
        raise RuntimeError("unsupported emitted wide-slot mode")
    dispatch="".join(function_parts(part,DISPATCH_SIG))
    native_variant = "specialized_u32" if "Runtime::store_u32_to(span2" in dispatch else "generic_word"
    if native_variant=="specialized_u32":
        methods=(WINDOW_SIG,*NEW_METHODS)
        marker="Runtime::store_u32_to(span2,0,0,x[3])?;"
    else:
        methods=(WINDOW_SIG,LOAD_SIG,STORE_SIG)
        marker="Runtime::store_to(span2,54,0,0,x[3])?;"
    address="".join(function_parts(runtime,ADDRESS_SIG))
    whole_tick,tail=tick_tail(runtime)
    native_methods=["".join(function_parts(runtime,s)) for s in methods]
    template=(HERE/"memory_harness.rs.in").read_text()
    def candidate(body):
        result=replace_once(template,"// @ADDRESS@",address)
        result=replace_once(result,"// @TICK_TAIL@",tail)
        result=replace_once(result,"// @NATIVE_METHODS@","\n".join(native_methods))
        return replace_once(result,"// @DISPATCH@",body)
    candidates={
        "positive":candidate(dispatch),
        "wrong_store":candidate(replace_once(dispatch,marker,marker.replace("x[3]","x[3]^1"))),
        "wrong_fuel":candidate(replace_once(dispatch,"rt.tick(5)?;","rt.tick(4)?;")),
    }
    if not all(candidates["positive"].count(body)==1 for body in (address,tail,dispatch,*native_methods)):
        raise RuntimeError("positive harness lost actual native or dispatched body")
    hashes={}
    for name,source in candidates.items():
        path=output/f"{name}.rs";path.write_text(source);hashes[path.name]=digest(path.read_bytes())
    if any(paths[name].read_bytes()!=old for name,old in data.items()):
        raise RuntimeError("proof preparation altered actual emitted code")
    evidence={
        "status":"prepared_not_verified","native_variant":native_variant,
        "checkout_revision":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
        "compiler_sha256":digest(compiler.read_bytes()),"wat_sha256":digest(WAT),
        "emitted_part_sha256":digest(data["src/part0.rs"]),
        "emitted_runtime_sha256":digest(data["src/runtime.rs"]),
        "emitted_lib_sha256":digest(data["src/lib.rs"]),
        "emitted_manifest_sha256":digest(data["Cargo.toml"]),
        "actual_address_sha256":digest(address.encode()),
        "actual_dispatch_sha256":digest(dispatch.encode()),
        "actual_native_methods_sha256":[digest(m.encode()) for m in native_methods],
        "actual_tick_sha256":digest(whole_tick.encode()),"copied_tick_tail_sha256":digest(tail.encode()),
        "scope":"8 byte memory, typed i32 address/value, u64 fuel, four low/high slots, two globals; no native polling/link/execute",
        "unwind_bound":64,"candidates":hashes,
    }
    (output/"generation.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))
    for name in candidates:
        # Test both the real guest edition and a standalone pre-2021 prelude.
        # Kani's standalone compiler did not import TryFrom by default.
        for edition,log_label in (("2024","ordinary"),("2015","standalone2015")):
            binary=output/f"{name}.{edition}.test"
            subprocess.run(["rustc",f"--edition={edition}","--test",str(output/f"{name}.rs"),"-o",str(binary)],check=True,timeout=60)
            proc=subprocess.run([str(binary)],text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=30)
            (output/f"{name}.{log_label}.log").write_text(proc.stdout)
            expected=0 if name=="positive" else 101
            if proc.returncode!=expected or (expected and "igata_memory_dispatch_outcome" not in proc.stdout):
                raise RuntimeError(f"{edition} finite wiring smoke failed unexpected reason")
            print(proc.stdout,end="")
    return evidence

def verify(args,evidence):
    out=args.output.resolve()
    version=subprocess.check_output(["kani","--version"],text=True,timeout=30)
    if not re.search(r"\b0\.69\.0\b",version):raise RuntimeError("wrong pinned Kani version")
    reports={}
    labels=("igata_memory_dispatch_outcome","igata_memory_unrelated_state")
    for name in ("positive","wrong_store","wrong_fuel"):
        path=out/f"{name}.rs"
        if digest(path.read_bytes())!=evidence["candidates"][path.name]:
            raise RuntimeError("candidate digest mismatch")
        result=subprocess.run(["kani",path.name,"--harness","prove_memory","--output-format","regular"],
            cwd=out,timeout=180,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        (out/f"{name}.kani.log").write_text(result.stdout)
        print(result.stdout,end="")
        reports[name]=require_result(result.returncode,result.stdout,labels,
            None if name=="positive" else labels[0],4)
    evidence.update(status="bounded_model_check_passed",kani_version=version.strip(),runs=reports)
    (out/"kani_evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--run-kani",action="store_true")
    a=p.parse_args();evidence=generate(a)
    if a.run_kani:verify(a,evidence)

if __name__=="__main__":
    main()
