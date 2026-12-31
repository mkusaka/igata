#!/usr/bin/env python3
"""Prepare and optionally Kani-check actual signed wrapping_rem dispatchers.

Signed wrapping_rem is unsupported by pinned Verus. This overlapping Kani
cut uses the exact selected native arms and actual dispatch, but an explicitly
bounded operand domain, not full arbitrary i32/i64 equivalence.
"""
from __future__ import annotations
import argparse,json,pathlib,re,subprocess,sys,tempfile
HERE=pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode=True
sys.path.insert(0,str(HERE.parent))
from verify_chain import ROOT,DISPATCH_SIG,digest,function_parts,replace_once
from verify_control import tick_tail
from verify_division import NATIVE_SIG,project_native
from run import require_result

REM_OPS={
    "i32_rem_s":(32,"rem_s","RemS",0x6f,"i.wrapping_rem(j) as u32 as u64","(i.wrapping_rem(j) as u32 as u64) ^ 1u64"),
    "i64_rem_s":(64,"rem_s","RemS",0x81,"s.wrapping_rem(t) as u64","(s.wrapping_rem(t) as u64) ^ 1u64"),
}
LABELS=("igata_signed_rem_dispatch_outcome","igata_signed_rem_unrelated_state")
NAMES=("positive","wrong_value","wrong_zero","wrong_overflow_pair","wrong_fuel")

def prepare(args):
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=False)
    compiler=args.igata_bin.resolve(strict=True)
    evidence={"status":"prepared_not_verified","compiler_sha256":digest(compiler.read_bytes()),
        "checkout_revision":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
        "compiler_source_revision":args.compiler_source_revision,
        "scope":"fixed signed-rem dispatcher; symbolic i8 plus seven exact boundary alternatives per low operand, symbolic high u32 slot bits for i32, arbitrary u64 fuel/initial scratch/high/global slots and four memory bytes; actual deterministic tick tail only; not full signed range or native host polling/link/execute",
        "unwind_bound":64,"covers_expected":5,"operators":{}}
    template=(HERE/"signed_rem_harness.rs.in").read_text()
    for op in args.op:
        bits,wasm_op,_,code,expr,wrong_expr=REM_OPS[op]
        case=out/op;case.mkdir()
        wat=f'(module (func (export "{op}") (param i{bits} i{bits}) (result i{bits}) local.get 0 local.get 1 i{bits}.{wasm_op}))\n'.encode()
        (case/"input.wat").write_bytes(wat);guest=case/"guest"
        subprocess.run([str(compiler),"compile",str(case/"input.wat"),"-o",str(guest)],check=True,timeout=120)
        paths={n:guest/n for n in ("src/part0.rs","src/runtime.rs","src/lib.rs","Cargo.toml")}
        data={n:p.read_bytes() for n,p in paths.items()}
        if data["src/lib.rs"].count(b"pub const WIDE:bool=false;")!=1:raise ValueError("unsupported wide slots")
        runtime=data["src/runtime.rs"].decode();part=data["src/part0.rs"].decode()
        native_body,projection=project_native(runtime,op,REM_OPS)
        dispatch="".join(function_parts(part,DISPATCH_SIG))
        if dispatch.count(f"x[2]=binary({code},x[2],x[3])?;")!=1:raise ValueError("actual signed remainder opcode/dispatch changed")
        tick_whole,tick=tick_tail(runtime)
        def make(n,d):
            text=template
            for mark,value in {"@BITS@":str(bits),"@MASK@":str(2**bits-1),"@SIGN@":str(2**(bits-1)),"@MOD@":str(2**bits),
                "// @TICK_TAIL@":tick,"// @BINARY@":NATIVE_SIG+n,"// @DISPATCH@":d}.items():
                text=replace_once(text,mark,value)
            return text
        a,b=("i","j") if bits==32 else ("s","t")
        wrong_overflow=f"if {a} == i{bits}::MIN && {b} == -1 {{ return Err(Trap::IntegerOverflow) }} else {{ {expr} }}"
        bodies={"positive":(projection,dispatch),
            "wrong_value":(replace_once(projection,f"=> {expr},",f"=> {wrong_expr},"),dispatch),
            "wrong_zero":(replace_once(projection,"=> return Err(Trap::IntegerDivisionByZero),","=> return Err(Trap::IntegerOverflow),"),dispatch),
            "wrong_overflow_pair":(replace_once(projection,f"=> {expr},",f"=> {wrong_overflow},"),dispatch),
            "wrong_fuel":(projection,replace_once(dispatch,"rt.tick(1)?;","rt.tick(0)?;"))}
        hashes={};ordinary={}
        for name,(n,d) in bodies.items():
            candidate=make(n,d)
            if candidate.count(NATIVE_SIG+n)!=1 or candidate.count(d)!=1 or candidate.count(tick)!=1:
                raise ValueError("candidate lost exact actual fragment")
            file=case/f"{name}.rs";file.write_text(candidate);hashes[file.name]=digest(file.read_bytes())
            ordinary[name]={}
            # Only transient ordinary executables, preserve actual source/logs
            # and avoid accumulating multi-MiB duplicate test binaries.
            with tempfile.TemporaryDirectory(prefix="igata-rem-smoke-") as tmp:
                for edition in ("2024","2015"):
                    binary=pathlib.Path(tmp)/f"{edition}.test"
                    subprocess.run(["rustc",f"--edition={edition}","--test",str(file),"-o",str(binary)],check=True,timeout=60)
                    proc=subprocess.run([str(binary)],text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=30)
                    (case/f"{name}.{edition}.ordinary.log").write_text(proc.stdout)
                    if name=="positive":
                        if proc.returncode!=0 or "test result: ok. 1 passed; 0 failed" not in proc.stdout:raise RuntimeError("ordinary positive wiring failure")
                    elif proc.returncode!=101 or LABELS[0] not in proc.stdout or "test result: FAILED. 0 passed; 1 failed" not in proc.stdout:raise RuntimeError("ordinary negative failed unrelatedly")
                    ordinary[name][edition]={"exit":proc.returncode,"log_sha256":digest(proc.stdout.encode())}
        if any(paths[n].read_bytes()!=b for n,b in data.items()):raise RuntimeError("ordinary artifact mutated")
        evidence["operators"][op]={"wat_sha256":digest(wat),"part_sha256":digest(data["src/part0.rs"]),
            "runtime_sha256":digest(data["src/runtime.rs"]),"lib_sha256":digest(data["src/lib.rs"]),
            "manifest_sha256":digest(data["Cargo.toml"]),"actual_native_binary_body_sha256":digest(native_body.encode()),
            "selected_native_projection_sha256":digest(projection.encode()),"actual_dispatch_sha256":digest(dispatch.encode()),
            "actual_tick_sha256":digest(tick_whole.encode()),"actual_tick_tail_sha256":digest(tick.encode()),
            "finite_cases_per_edition":972 if bits==32 else 486,"candidates":hashes,"ordinary":ordinary}
        (out/"generation.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))
    return evidence

def write_json(path,data):
    temporary=path.with_suffix(path.suffix+".tmp")
    temporary.write_text(json.dumps(data,indent=2)+"\n")
    temporary.replace(path)

def raw_output(value):
    if isinstance(value,bytes):return value
    if value is None:return b""
    return value.encode()

def run_kani(args,evidence):
    out=args.output.resolve()
    version=subprocess.check_output(["kani","--version"],text=True,timeout=30)
    if not re.search(r"\b0\.69\.0\b",version):raise RuntimeError("wrong pinned Kani version")
    variants=tuple(args.variant)
    if len(set(variants))!=len(variants) or any(n not in NAMES for n in variants):
        raise ValueError("bad variant registry")
    reports={op:{} for op in evidence["operators"]}
    progress={"status":"running","kani_version":version.strip(),
        "generation_sha256":digest((out/"generation.json").read_bytes()),
        "selected_variants":list(variants),"selected_operators":list(reports),
        "runs":reports}
    progress_path=out/"kani_progress.json"
    failures=[]
    write_json(progress_path,progress)
    for op,info in evidence["operators"].items():
        case=out/op
        for name in variants:
            file=case/f"{name}.rs";log_path=case/f"{name}.kani.log"
            receipt_path=case/f"{name}.kani.receipt.json"
            expected=info["candidates"][file.name]
            receipt={"operator":op,"variant":name,"candidate_sha256":expected,
                "status":"running","timeout_seconds":180,
                "expected_outcome":"positive" if name=="positive" else "intended_negative",
                "expected_covers":5,"required_labels":list(LABELS)}
            reports[op][name]=receipt
            # Persist a started receipt before spawning. A runner shutdown
            # may stop all further processing; never turn it into success.
            write_json(receipt_path,receipt);write_json(progress_path,progress)
            if digest(file.read_bytes())!=expected:
                receipt.update(status="rejected",reason="candidate digest mismatch")
            else:
                try:
                    result=subprocess.run(["kani",file.name,"--harness","prove_rem","--output-format","regular"],
                        cwd=case,timeout=180,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
                    raw=raw_output(result.stdout);log_path.write_bytes(raw)
                    receipt.update(exit=result.returncode,raw_log_sha256=digest(raw),raw_log_bytes=len(raw))
                    try:
                        report=require_result(result.returncode,raw.decode(errors="replace"),
                            LABELS,None if name=="positive" else LABELS[0],5)
                    except RuntimeError as exc:
                        receipt.update(status="rejected",reason=str(exc),verification_result="unaccepted")
                    else:
                        receipt.update(status="accepted",result=report)
                except subprocess.TimeoutExpired as exc:
                    raw=raw_output(exc.stdout);log_path.write_bytes(raw)
                    receipt.update(status="timeout",exit=None,raw_log_sha256=digest(raw),
                        raw_log_bytes=len(raw),reason="Kani timeout; no proof result")
                except OSError as exc:
                    receipt.update(status="launch_failed",exit=None,reason=str(exc))
            if receipt["status"]!="accepted":failures.append((op,name,receipt["status"]))
            write_json(receipt_path,receipt);write_json(progress_path,progress)
            print(json.dumps(receipt,separators=(",",":")),flush=True)
    complete_registry=set(variants)==set(NAMES)
    if failures:
        progress["status"]="failed"
        progress["failures"]=failures
    elif complete_registry:
        progress["status"]="bounded_model_check_passed"
    else:
        progress["status"]="partial_accepted"
    write_json(progress_path,progress)
    if progress["status"]=="bounded_model_check_passed":
        evidence.update(status="bounded_model_check_passed",kani_version=version.strip(),runs=reports)
        write_json(out/"kani_evidence.json",evidence)
    print(json.dumps({"status":progress["status"],"selected":len(variants)*len(reports),
        "failures":failures}),flush=True)
    if failures:raise RuntimeError("one or more signed remainder cases unaccepted")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--op",nargs="+",choices=REM_OPS,default=list(REM_OPS))
    p.add_argument("--compiler-source-revision")
    p.add_argument("--variant",nargs="+",choices=NAMES,default=list(NAMES))
    p.add_argument("--run-kani",action="store_true")
    a=p.parse_args();e=prepare(a)
    if a.run_kani:run_kani(a,e)
if __name__=="__main__":main()
