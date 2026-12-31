#!/usr/bin/env python3
"""Prepare exact terminal literal reduction Kani proof, separate 32/64 lanes.

Ordinary finite wiring does not establish symbolic verification. Kani
0.69.0 and the shared strict outcome parser are required for actual proof.
"""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
HERE=Path(__file__).resolve().parent
sys.dont_write_bytecode=True
sys.path.insert(0,str(HERE.parent))
from verify_optimizer_selector import digest,replace_once,source_pin
SOURCE="d2b1a1e8f604e897869f0439ea2532ba0b2c8d016ff47567d7a1af1cb11288f4"
LITERAL="1f9be24a7975671d27045da4da0e77985d5705eb54369f6d677100560b981e80"
CLOSURE="dc665dcb317b273208545329aea7badb2ce1eb170a374064b3183832bc198e3c"
ENUM="""enum Reduction {
    Constant(u64),
    Pass { right: bool, word: bool },
}"""
LABEL="igata_optimizer_terminal_literal"
MUTANTS={
 "left_subzero":("1 if !left && n == 0","1 if n == 0"),
 "signed_div_minus1":("3 | 4 if !left && n == 1","3 | 4 if !left && (n == 1 || op == 3 && n == mask)"),
 "unsigned_rem_mask":("n == 1 || op == 5 && n == mask","n == 1 || n == mask"),
 "wrong_shift_mask":("if word { 31 } else { 63 }","if word { 15 } else { 31 }"),
 "multiply_one_wrong_side":("2 if n == 1 => pass(left)","2 if n == 1 => pass(!left)"),
}
def extract(data:bytes)->tuple[str,str]:
    if digest(data)!=SOURCE:raise ValueError("changed source requires re-admission")
    s=data.decode();prefix="match op {\n        0 | 8 | 9 if n == 0"
    closure="let pass = |right| Some(Pass { right, word });"
    if s.count(ENUM)!=1 or s.count(closure)!=1 or digest(closure.encode())!=CLOSURE or s.count(prefix)!=1:
        raise ValueError("changed/ambiguous exact fragment")
    i=s.index(prefix);start=s.index("{",i);level=0
    for j in range(start,len(s)):
        if s[j]=="{":level+=1
        elif s[j]=="}":
            level-=1
            if level==0:
                body=s[i:j+1]
                if digest(body.encode())!=LITERAL:raise ValueError("changed literal match")
                return closure,body
    raise ValueError("unbalanced literal match")

def ordinary(rustc:str,target:Path,bad:bool)->dict:
    with tempfile.TemporaryDirectory(prefix="igata-terminal-ordinary-") as tmp:
        exe=Path(tmp)/"ordinary"
        comp=subprocess.run([rustc,"--test","--edition=2024",str(target),"-o",str(exe)],
                capture_output=True,text=True,timeout=60,check=True)
        run=subprocess.run([str(exe),"--test-threads=1"],capture_output=True,text=True,timeout=60)
    log=comp.stdout+comp.stderr+run.stdout+run.stderr
    target.with_suffix(".ordinary.log").write_text(log)
    if bad:
        if run.returncode!=101 or LABEL not in log or "1 failed" not in log:
            raise ValueError("ordinary negative not rejected on expected label")
    elif run.returncode!=0 or "1 passed; 0 failed" not in log:
        raise ValueError("ordinary positive failed")
    return {"exit":run.returncode,"expected_failure":bad,"log_sha256":digest(log.encode()),"scope":"finite wiring only"}

def prepare(source:Path,out:Path,rustc:str,guard_path:Path|None=None,min_free:int=0)->None:
    data=source.read_bytes();closure,body=extract(data)
    template=(HERE/"optimizer_terminal_literal.rs.in").read_text()
    out.mkdir(parents=True,exist_ok=False)
    generation={"status":"prepared_not_verified","source_pin":source_pin(source,data),
       "source_sha256":digest(data),"closure_sha256":CLOSURE,"literal_match_sha256":LITERAL,
       "enum_sha256":digest(ENUM.encode()),"template_sha256":digest(template.encode()),
       "ordinary_rustc_version":subprocess.check_output([rustc,"--version"],text=True).strip(),
       "ordinary_cases_per_positive":15360,"kani_covers_expected_per_width":12,"candidates":{},"ordinary":{}}
    for name,fragment in {"positive":body,**{n:replace_once(body,o,v) for n,(o,v) in MUTANTS.items()}}.items():
        if guard_path is not None and shutil.disk_usage(guard_path).free<min_free:
            raise RuntimeError("capacity guard breached before ordinary "+name)
        code=replace_once(replace_once(replace_once(template,"@REDUCTION@",ENUM),"@PASS@",closure),"@LITERAL@",fragment)
        if code.count(fragment)!=1 or code.count(closure)!=1 or code.count(ENUM)!=1:
            raise ValueError("exact fragment not preserved")
        target=out/(name+".rs");target.write_text(code)
        generation["candidates"][target.name]=digest(target.read_bytes())
        generation["ordinary"][name]=ordinary(rustc,target,name!="positive")
        print(name,generation["ordinary"][name]["exit"],flush=True)
    (out/"optimizer_terminal_generation.json").write_text(json.dumps(generation,indent=2)+"\n")

def model_check(out:Path,width:int,timeout:int)->None:
    from run import require_result
    evidence=json.loads((out/"optimizer_terminal_generation.json").read_bytes())
    if evidence["status"]!="prepared_not_verified":raise ValueError("unexpected initial generation")
    for name,h in evidence["candidates"].items():
        if digest((out/name).read_bytes())!=h:raise ValueError("changed candidate")
    version=subprocess.check_output(["kani","--version"],text=True,timeout=30).strip()
    if not re.search(r"\b0\.69\.0\b",version):raise RuntimeError("wrong Kani version")
    runs={}
    for name in ("positive",*MUTANTS):
        started={"status":"started_not_verified","width":width,"candidate":name,"candidate_sha256":evidence["candidates"][name+".rs"],"kani_version":version}
        receipt=out/f"{name}.width{width}.receipt.json"
        receipt.write_text(json.dumps(started,indent=2)+"\n")
        command=["kani",name+".rs","--harness",f"prove_terminal_literal{width}","--output-format","regular"]
        logpath=out/f"{name}.width{width}.kani.log"
        try:
            run=subprocess.run(command,cwd=out,timeout=timeout,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        except subprocess.TimeoutExpired as e:
            partial=e.stdout or b""
            logpath.write_bytes(partial.encode() if isinstance(partial,str) else partial)
            receipt.write_text(json.dumps({**started,"status":"timed_out_not_verified","raw_log_sha256":digest(logpath.read_bytes()),"command":command},indent=2)+"\n")
            raise
        logpath.write_text(run.stdout)
        try:
            result=require_result(run.returncode,run.stdout,(LABEL,),None if name=="positive" else LABEL,12)
        except Exception:
            receipt.write_text(json.dumps({**started,"status":"unexpected_not_verified","raw_log_sha256":digest(logpath.read_bytes()),"exit":run.returncode,"command":command},indent=2)+"\n")
            raise
        result.update({"status":"verified_expected_result","width":width,"candidate_sha256":started["candidate_sha256"],
                       "raw_log_sha256":digest(logpath.read_bytes()),"kani_version":version,"command":command})
        receipt.write_text(json.dumps(result,indent=2)+"\n")
        runs[name]=result
        print(name,width,"verified expected outcome",flush=True)
    evidence.update({"status":"bounded_model_check_passed","width":width,"kani_version":version,"runs":runs})
    (out/f"optimizer_terminal_width{width}_kani_evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")

def main()->None:
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source",type=Path,default=HERE.parent.parent/"src/lower/expressions.rs")
    p.add_argument("--output",required=True,type=Path)
    p.add_argument("--rustc",default="rustc")
    p.add_argument("--run-kani",action="store_true")
    p.add_argument("--width",type=int,choices=(32,64))
    p.add_argument("--timeout",type=int,default=180)
    p.add_argument("--guard-path",type=Path)
    p.add_argument("--min-free-bytes",type=int,default=0)
    a=p.parse_args()
    if a.run_kani:
        if a.width is None:raise ValueError("choose independent width")
        model_check(a.output.resolve(),a.width,a.timeout)
    else:prepare(a.source.resolve(),a.output.resolve(),a.rustc,a.guard_path,a.min_free_bytes)
if __name__=="__main__": main()
