#!/usr/bin/env python3
"""Verify actual equal-source match, and independent literal rule semantics.

The actual literal match uses or-patterns with guards unsupported by the
pinned Verus. It is pinned but never counted as an exact executable proof.
"""
from __future__ import annotations
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_optimizer_selector import digest, replace_once, source_pin

SOURCE = "d2b1a1e8f604e897869f0439ea2532ba0b2c8d016ff47567d7a1af1cb11288f4"
SEMANTICS = "2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076"
SAME = "b82ce6f17187938e246bba5b43ea5646e93f9f2d342cf25fadd36a242ab1466c"
LITERAL = "1f9be24a7975671d27045da4da0e77985d5705eb54369f6d677100560b981e80"
PASS = "dc665dcb317b273208545329aea7badb2ce1eb170a374064b3183832bc198e3c"
SAME_MUTANTS = {
    "same_wrong_zero": ("1 | 9 => Some(Constant(0))", "1 | 9 => Some(Constant(1))"),
    "same_wrong_pass": ("7 | 8 => pass(false)", "7 | 8 => Some(Constant(0))"),
}
MODEL_MUTANTS = {
    "left_sub_zero": ("op==1&&!left&&n==0", "op==1&&n==0"),
    "signed_div_minus1": ("(op==3||op==4)&&!left&&n==1", "(op==3||op==4)&&!left&&(n==1||op==3&&n==mask)"),
    "unsigned_rem_mask": ("(n==1||op==5&&n==mask)", "(n==1||n==mask)"),
    "wrong_shift_mask": ("if word{31u64}else{63u64}", "if word{15u64}else{63u64}"),
    "and_mask_zero": ("else if op==7&&n==mask{Some(Pass{right:left,word})}", "else if op==7&&n==mask{Some(Constant(0))}"),
    "or_mask_zero": ("else if op==8&&n==mask{Some(Constant(mask))}", "else if op==8&&n==mask{Some(Constant(0))}"),
    "mul_one_wrong_side": ("else if op==2&&n==1{Some(Pass{right:left,word})}", "else if op==2&&n==1{Some(Pass{right:!left,word})}"),
    "zero_shift_wrong_result": ("else if 10<=op<=14&&left&&n==0{Some(Constant(0))}", "else if 10<=op<=14&&left&&n==0{Some(Pass{right:true,word})}"),
}

def block(source: str, prefix: str, required: str) -> str:
    if source.count(prefix)!=1: raise ValueError("ambiguous source match")
    i = source.index(prefix)
    start = source.index("{", i)
    level = 0
    for j in range(start, len(source)):
        if source[j] == "{": level += 1
        elif source[j] == "}":
            level -= 1
            if level == 0:
                text = source[i:j+1]
                if digest(text.encode()) != required: raise ValueError("source match changed")
                return text
    raise ValueError("unbalanced body")

def source_parts(source: bytes) -> tuple[str,str,str,str]:
    if digest(source) != SOURCE: raise ValueError("changed source; exact re-admission required")
    text = source.decode()
    same = block(text, "match op {\n            1 | 9 => Some(Constant(0))", SAME)
    literal = block(text, "match op {\n        0 | 8 | 9 if n == 0", LITERAL)
    original = "let pass = |right| Some(Pass { right, word });"
    if text.count(original)!=1 or digest(original.encode())!=PASS:
        raise ValueError("pass closure changed")
    prefix = "let pass = |right: bool| -> (res:Option<Reduction>) ensures res==Some(Pass{right,word}) { "
    expression = "Some(Pass { right, word })"
    annotated = prefix + expression + " };"
    if "let pass = |right| " + annotated[len(prefix):-3] + ";" != original:
        raise ValueError("proof annotation erasure does not recover the exact closure")
    return same, literal, original, annotated

def overlays(template: str, same: str, annotated: str) -> dict[str,str]:
    positive = replace_once(replace_once(template,"@PASS@",annotated),"@SAME@",same)
    if positive.count(same)!=1 or positive.count(annotated)!=1: raise ValueError("actual fragment missing")
    variants = {"positive":positive,**{n:replace_once(positive,same,replace_once(same,old,new))
                                      for n,(old,new) in SAME_MUTANTS.items()}}
    begin = positive.index("spec fn literal_model(")
    end = positive.index("fn terminal_same(", begin)
    model = positive[begin:end]
    bad = []
    for name,(old,new) in MODEL_MUTANTS.items():
        bad.append(replace_once(model,old,new).replace("literal_model","literal_model_"+name))
    end = positive.rfind("}")
    variants["literal_models_negative"] = positive[:end]+"\n"+"\n".join(bad)+"\n"+positive[end:]
    return variants

def run_case(verus:Path,target:Path,name:str,timeout:int)->dict:
    command=[str(verus),"--crate-type","lib","--num-threads","1","--no-cheating","--multiple-errors","10",str(target)]
    run=subprocess.run(command,cwd=target.parent,capture_output=True,text=True,timeout=timeout)
    log=run.stdout+run.stderr
    target.with_suffix(".log").write_text(log)
    summary=re.findall(r"verification results:: (\d+) verified, (\d+) errors",log)
    if len(summary)!=1: raise ValueError(f"no unique verification result {name}")
    verified,errors=map(int,summary[0])
    diag=[l for l in log.splitlines() if l.startswith("error:")]
    labels=[] if name=="positive" else ["ensures match out{Some(r)=>source_value(word,op,v,v)==Some(apply(r,v,v)),None=>true}"] if name in SAME_MUTANTS else ["literal_model_"+n for n in MODEL_MUTANTS]
    if name=="positive":
        if (verified,errors,run.returncode)!=(178,0,0) or diag: raise ValueError("positive failed")
    else:
        postconditions=re.findall(r"error: postcondition not satisfied\n(.*?failed this postcondition)",log,re.S)
        matched=[]
        for diagnostic in postconditions:
            candidates=[label for label in labels if label in diagnostic]
            if len(candidates)!=1: raise ValueError(f"unexpected obligation {name}: {diagnostic}")
            matched+=candidates
        other=[l for l in diag if l!="error: postcondition not satisfied" and not l.startswith("error: aborting due to")]
        min_positive=177 if name in SAME_MUTANTS else 178
        if run.returncode!=1 or errors!=len(labels) or verified<min_positive or sorted(matched)!=sorted(labels) or other:
            raise ValueError(f"negative wrong result {name}")
    return {"verification":{"verified":verified,"errors":errors,"exit":run.returncode},
        "generated_sha256":digest(target.read_bytes()),"log_sha256":digest(log.encode()),
        "intended_postconditions":labels,"other_errors":0,"command_options":command[1:-1]}

def main()->None:
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--verus",type=Path,required=True)
    p.add_argument("--source",type=Path,default=HERE.parent/"src/lower/expressions.rs")
    p.add_argument("--semantics",type=Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--out",type=Path,required=True)
    p.add_argument("--timeout",type=int,default=120)
    p.add_argument("--guard-path",type=Path)
    p.add_argument("--min-free-bytes",type=int,default=0)
    a=p.parse_args()
    source,semantics,out,verus=a.source.resolve(),a.semantics.resolve(),a.out.resolve(),a.verus.resolve()
    data=source.read_bytes();spec=semantics.read_bytes()
    if digest(spec)!=SEMANTICS: raise ValueError("independent source model changed")
    same,literal,original,annotated=source_parts(data)
    template=(HERE/"optimizer_terminal_template.rs.in").read_text()
    evidence={"status":"verified_exact_equal_source_match_and_independent_literal_rule_model",
       "source_pin":source_pin(source,data),"source_sha256":digest(data),
       "semantics_pin":source_pin(semantics,spec),"semantics_sha256":digest(spec),
       "same_match_sha256":digest(same.encode()),"pass_closure_sha256":digest(original.encode()),
       "actual_literal_match_sha256":digest(literal.encode()),"actual_literal_verus_status":"unsupported_or_pattern_with_match_guard_not_verified",
       "template_sha256":digest(template.encode()),"verus_version":subprocess.check_output([str(verus),"--version"],text=True).strip(),
       "cases":{}}
    out.mkdir(parents=True,exist_ok=False)
    (out/"wasm_semantics.rs").write_bytes(spec)
    for name,code in overlays(template,same,annotated).items():
        if a.guard_path is not None and shutil.disk_usage(a.guard_path).free<a.min_free_bytes:
            raise RuntimeError("capacity guard breached before case "+name)
        target=out/(name+".rs");target.write_text(code)
        evidence["cases"][name]=run_case(verus,target,name,a.timeout)
        print(name,evidence["cases"][name]["verification"],flush=True)
    evidence["positive_verified"]=178
    evidence["negative_exact_same_cases"]=2
    evidence["negative_independent_literal_cases"]=8
    evidence["ordinary_cargo_or_runtime_changes"]=False
    (out/"evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")

if __name__ == "__main__": main()
