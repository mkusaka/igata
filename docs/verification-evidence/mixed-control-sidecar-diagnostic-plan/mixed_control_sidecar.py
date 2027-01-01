#!/usr/bin/env python3
"""Offline, verification-only experiment on a *fresh* mixed guest, not a replacement for native Runtime."""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

sys.dont_write_bytecode=True
INPUT="76e7d41e0e5dcdf3b93b679c6608ae7f6dae7b1e87e4d878fe55ab048a68d189"
SEM="2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076"
BRANCH="e05e07c6b8bd502c0903effc5a03501c2912dc723c9233d9496f91181d09eff6"
CASES={"Pick":("igata_cfg_pick",0,"branch",3,5),"RepeatUntilZero":("igata_cfg_repeat",1,"countdown",4,7)}
TEMPLATES={"Pick":"pick_client.rs.in","RepeatUntilZero":"repeat_client.rs.in"}
SPEC=("typed_control_spec.vir","libtyped_control_spec.rlib")
FLAGS=["--crate-type","lib","--num-threads","1","--no-cheating","--multiple-errors","10"]
MATERIAL=Path(__file__).resolve().parent
class Refused(Exception): pass
def need(ok,code):
    if not ok: raise Refused(code)
def canonical(obj):
    return (json.dumps(obj,sort_keys=True,separators=(",",":"),ensure_ascii=True)+"\n").encode()
def sha(data): return hashlib.sha256(data).hexdigest()
def hfile(p):
    need(p.is_file() and not p.is_symlink(),"file_type")
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def read(p):
    need(p.is_file() and not p.is_symlink() and p.stat().st_size<=8*2**20,"receipt_type_size")
    return json.loads(p.read_bytes())
def put(p,value):p.write_bytes(canonical(value))
def pin(p,want):need(hfile(p)==want,"file_digest")
def ordinary_tree(guest):
    need(guest.is_dir() and not guest.is_symlink(),"guest_type")
    res={};total=0
    for p in sorted(guest.rglob("*")):
        need(not p.is_symlink(),"guest_symlink")
        rel=p.relative_to(guest).as_posix()
        need(re.fullmatch(r"[A-Za-z0-9_./+\-]+",rel) and not ({"target",".igata-writing",".git"} & set(p.relative_to(guest).parts)),"guest_path")
        if p.is_dir():continue
        need(p.is_file(),"guest_file")
        total+=p.stat().st_size
        need(total<=100*2**20 and len(res)<10000,"guest_inventory_cap")
        res[rel]=hfile(p)
    need({"Cargo.toml","src/lib.rs","src/runtime.rs","src/part0.rs"}<=res.keys(),"guest_inventory")
    return res
def artifacts(name):
    cn=CASES[name][0];return (cn+".vir","lib"+cn+".rlib",*SPEC)
def pinned_origin(a,name):
    from typed_control_wasm import decode
    from verify_typed_control import actual_overlay,bindings
    from verify_control import tick_tail
    from verify_countdown_failure import strengthen
    from verify_countdown_failure_frame import annotate
    origin=a.origin;guest=origin/"guest";base=read(origin/"evidence.json")
    need(base["status"]=="verified_named_typed_control_artifact" and base["input_sha256"]==INPUT,"fresh_origin")
    pin(origin/"input.wasm",INPUT);pin(origin/"decoded.json",base["decoded_sha256"]);pin(a.igata_bin,base["compiler_sha256"])
    need(set(base["ordinary_generated_hashes"])=={"src/lib.rs","src/part0.rs","src/runtime.rs","Cargo.toml"},"ordinary_manifest_keys")
    for n,h in base["ordinary_generated_hashes"].items():pin(guest/n,h)
    need(base["independent_semantics_sha256"]==SEM and base["branch_constants_semantics_sha256"]==BRANCH,"source_semantics")
    model=origin/"source-model";pin(model/"wasm_semantics.rs",SEM);pin(model/"wasm_branch_constants.rs",BRANCH)
    need(set(base["source_artifacts"])==set(SPEC),"source_export_set")
    for n in SPEC:pin(model/n,base["source_artifacts"][n])
    need((base["source_export"]["exit"],base["source_export"]["verified"],base["source_export"]["errors"])==(0,164,0),"source_export")
    pin(model/"export.log",base["source_export"]["log_sha256"])
    rows=decode((origin/"input.wasm").read_bytes())
    need(len(rows)==2 and [x.export for x in rows]==list(CASES),"input_names")
    _,idx,kind,slots,expected=CASES[name];f=rows[idx];row=base["functions"][idx]
    need(all(row[k]==v for k,v in f.record().items()) and (f.index,f.kind,f.slots,f.arity)==(idx,kind,slots,1),"typed_record")
    if name=="Pick": need((f.taken,f.not_taken)==(0xffff_ffff,0x8000_0000),"branch_constants")
    lib=(guest/"src/lib.rs").read_text();part=(guest/"src/part0.rs").read_text()
    need(lib.count("pub const WIDE:bool=false;")==1,"wide_configuration")
    (sig,body),func,target=bindings(lib,part,rows)[idx]
    need((target,func,sha(body.encode()))==(idx,row["func_entry"],row["actual_dispatch_sha256"]),"actual_binding")
    fulltick,tail=tick_tail((guest/"src/runtime.rs").read_text())
    need(sha(fulltick.encode())==base["native_tick_sha256"] and sha(tail.encode())==base["native_tick_tail_sha256"],"tick_tail")
    src=actual_overlay(f,target,sig,body,tail)
    exact=origin/f"f{idx}"/"positive.rs"
    need(src.encode()==exact.read_bytes() and sha(src.encode())==row["candidates"]["positive"],"base_overlay")
    need(set(row["results"])=={"positive","wrong_value","wrong_fuel"},"underlying_cases")
    for case,p in row["results"].items():pin(origin/f"f{idx}"/(case+".log"),p["log_sha256"])
    need(set(row["results"])=={"positive","wrong_value","wrong_fuel"} and row["results"]["positive"]["exit"]==0 and
         row["results"]["positive"]["errors"]==0 and all(row["results"][c]["exit"]==1 and row["results"][c]["errors"]==1
         for c in ("wrong_value","wrong_fuel")),"underlying_proofs")
    lineage={"origin":hfile(origin/"evidence.json")}
    if name=="RepeatUntilZero":
        previous=read(a.failure/"evidence.json"); frame=read(a.frame/"evidence.json")
        for v,status in ((previous,"verified_exact_countdown_failure_fuel_and_progress"),(frame,"verified_exact_countdown_failure_frame")):
            need(v["status"]==status and v["selected_function"]==row and v["input_sha256"]==INPUT and
                 v["compiler_sha256"]==base["compiler_sha256"] and v["ordinary_generated_hashes"]==base["ordinary_generated_hashes"]
                 and v["source_artifacts"]==base["source_artifacts"] and v["results"]["positive"]["exit"]==0 and
                 v["results"]["positive"]["errors"]==0,"strong_frame_lineage")
        src=strengthen(src)
        need(src.encode()==(a.failure/"positive.rs").read_bytes() and sha(src.encode())==frame["prior_failure_overlay_sha256"]
             and sha(src.encode())==previous["candidate_hashes"]["positive"],"prior_countdown_overlay")
        src=annotate(src)
        need(src.encode()==(a.frame/"positive.rs").read_bytes() and sha(src.encode())==frame["candidate_hashes"]["positive"],"exact_frame_overlay")
        need(set(frame["results"])=={"positive","wrong_exit_temporary","wrong_raw_argument"} and
             all(frame["results"][c]["exit"]==1 and frame["results"][c]["errors"]==1 for c in ("wrong_exit_temporary","wrong_raw_argument")),"frame_negatives")
        for c,v in frame["results"].items():pin(a.frame/(c+".log"),v["log_sha256"])
        need(frame["results"]["positive"]["verified"]==expected,"frame_proofs")
        lineage.update(failure=hfile(a.failure/"evidence.json"),frame=hfile(a.frame/"evidence.json"))
    else:need(row["results"]["positive"]["verified"]==expected,"branch_proofs")
    identity={"schema":"igata.named.control.sidecar.v1","input":INPUT,"compiler":base["compiler_sha256"],
              "decode":base["decoded_sha256"],"selected":f.record(),"row":func,"target":target,
              "body":sha(body.encode()),"proof_source":sha(src.encode()),"ordinary":ordinary_tree(guest),
              "source_artifacts":base["source_artifacts"],"spec":[SEM,BRANCH],"lineage":lineage}
    return src,identity
def check_bundle(bundle,external,expected_name,a,expected,*,input_file=None,guest=None):
    ids=bundle/"identity.json"
    need(hfile(ids)==external,"external_pin")
    ident=read(ids)
    need(ident["selected"]["export"]==expected_name,"requested_export")
    need(canonical({k:v for k,v in ident.items() if k!="proof_artifacts"})==canonical(expected),"artifact_tuple")
    pin(a.origin/"input.wasm" if input_file is None else input_file,INPUT)
    need(ordinary_tree(a.origin/"guest" if guest is None else guest)==ident["ordinary"],"whole_guest")
    want=artifacts(expected_name)
    need(set(ident["proof_artifacts"])==set(want),"proof_inventory")
    need(set(p.name for p in bundle.iterdir())==set(want)|{"identity.json"},"bundle_inventory")
    for n in want:pin(bundle/n,ident["proof_artifacts"][n])
    need(all(ident["source_artifacts"][n]==ident["proof_artifacts"][n] for n in SPEC),"source_metadata")
    return ident
def deps(directory,crate_names):
    args=[]
    for n in crate_names:
        args+=["--import",n+"="+str(directory/(n+".vir")),"--extern",n+"="+str(directory/("lib"+n+".rlib"))]
    return args
def cases(name):
    text=(MATERIAL/TEMPLATES[name]).read_text()
    need(text.count("extern crate "+CASES[name][0]+";")==1,"client_crate")
    v="final(x)@[0]==expected_value(old(x)@[0]),"
    f="final(r).limits.fuel as int==old(r).limits.fuel as int-expected_charge(old(x)@[0]),"
    z=("final(x)@[2]==old(x)@[0]," if name=="Pick" else "final(x)@[2]==1u64,")
    rep={"wrong_value":(v,"final(x)@[0]==(expected_value(old(x)@[0]) ^ 1u64),"),
         "wrong_fuel":(f,"final(r).limits.fuel as int+1==old(r).limits.fuel as int-expected_charge(old(x)@[0]),"),
         "wrong_partial_frame":(z,("final(x)@[2]==0u64," if name=="Pick" else "final(x)@[2]==2u64,"))}
    data={"positive":(text,None)}
    for label,(old,new) in rep.items():
        need(text.count(old)==1 and new not in text,"client_oracle_shape")
        result=text.replace(old,new)
        line=next(i for i,x in enumerate(result.splitlines(),1) if x.strip()==new)
        data[label]=(result,(line,new))
    return data

def classify(log,code,filename,source,positive_count,marker):
    need(isinstance(log,bytes) and 0<len(log)<=131072,"verifier_output_size")
    try:txt=log.decode("utf8")
    except UnicodeError:raise Refused("verifier_encoding") from None
    need(not re.search(r"(?mi)^(warning|error\[[A-Z]\d+\])|recommendation not met|resource limit exceeded|timed out|internal compiler error",txt),
         "unexpected_diagnostic")
    chunks=[b.strip("\n") for b in re.split(r"(?m)(?=^(?:note:|warning:|error:|verification results::))",txt) if b.strip("\n")]
    sums=[];errors=[];timing=[]
    for b in chunks:
        m=re.fullmatch(r"verification results:: (\d+) verified, (\d+) errors",b)
        if m:
            sums.append((int(m[1]),int(m[2])));continue
        if b.startswith("error:"):
            errors.append(b);continue
        head=b.splitlines()[0]
        m=re.fullmatch(r"note: function body check (has been running for|finished in) \d+ seconds?",head)
        need(m,"unexpected_verifier_record")
        loc=re.findall(r"(?m)^\s*--> (\S+):(\d+):(\d+)$",b)
        need(len(loc)==1 and loc[0][0]==filename,"timing_source")
        line=int(loc[0][1]);ls=source.splitlines()
        need(0<line<=len(ls) and re.search(r"\bfn\s+\w+",ls[line-1]),"timing_function")
        need(all("/tmp/" not in x and "/home/" not in x and "/workspace/" not in x for x in b.splitlines()),"timing_path")
        timing.append((m[1],line))
    need(sums==[(positive_count-(marker is not None),int(marker is not None))],"summary_count")
    if marker is None:
        need(code==0 and not errors and chunks[-1].startswith("verification results::"),"positive_verdict")
    else:
        line,expression=marker
        need(code==1 and len(errors)==2 and errors[0].startswith("error: postcondition not satisfied\n")
             and re.fullmatch(r"error: aborting due to (?:1 previous error|previous error)",errors[1])
             and chunks[-2].startswith("verification results::") and chunks[-1]==errors[1],"negative_verdict")
        locations=re.findall(r"(?m)^\s*--> (\S+):(\d+):(\d+)$",errors[0])
        need(len(locations)==1 and locations[0][0]==filename and locations[0][1]==str(line) and
             int(locations[0][2])==len(source.splitlines()[line-1])-len(source.splitlines()[line-1].lstrip())+1 and
             source.splitlines()[line-1].strip()==expression and
             re.findall(r"(?m)^\s*"+str(line)+r"\s*\|[ \t]*(.*)$",errors[0])==[expression] and
             re.search(r"(?m)^\s*\|[ \t]*\^+[ \t]+failed this postcondition$",errors[0]),"negative_span")
    return {"exit":code,"verified":sums[0][0],"errors":sums[0][1],"raw_sha256":sha(log),"bytes":len(log),
            "wrong_claim_line":marker[0] if marker else None,"timing_observations":len(timing)}

def solve(a,scope,name,folder,file,flags,count,marker,audit):
    need(file.parent==folder and file.is_file() and not file.is_symlink(),"solver_input")
    raw_source=file.read_text()
    audit["last"]={"stage":scope,"case":name,"source_sha256":hfile(file)};publish(a,audit)
    # This child stays in the outer runner's bounded process group. It never launches another provider.
    with tempfile.TemporaryFile(dir=a.out) as tmp:
        try:
            proc=subprocess.run([str(a.verus),*FLAGS,*flags,file.name],cwd=folder,stdout=tmp,stderr=subprocess.STDOUT,
                                stdin=subprocess.DEVNULL,check=False,timeout=a.timeout)
        except subprocess.TimeoutExpired:raise Refused("solver_timeout") from None
        size=tmp.tell();need(size<=131072,"verifier_output_size");tmp.seek(0);log=tmp.read()
    audit["last"].update(exit=proc.returncode,bytes=len(log),raw_sha256=sha(log));publish(a,audit)
    result=classify(log,proc.returncode,file.name,raw_source,count,marker)
    audit["stages"][scope+"/"+name]={**result,"source_sha256":sha(raw_source.encode())}
    publish(a,audit)
def publish(a,audit):
    put(a.out/"control-sidecar-result.json",audit)
def emit(label,record):
    print(json.dumps({"event":label,**record},separators=(",",":"),sort_keys=True),flush=True)
def refusal(label,reason,check,observed):
    try:check()
    except Refused as ex:
        need(str(ex)==reason,"wrong_refusal_reason")
    else:raise Refused("missing_refusal")
    observed[label]=reason
def proof_job(a):
    a.out.mkdir(mode=0o700,exist_ok=False)
    audit={"schema":1,"status":"not_complete","stages":{},"controls":{},"identity":{},"last":{"stage":"inputs"}}
    publish(a,audit)
    try:
        original=ordinary_tree(a.origin/"guest")
        external_base=read(a.baseline_inventory)
        need(set(external_base)=={"schema","files","sha256"} and external_base["schema"]==1 and
             external_base["files"]==original and external_base["sha256"]==sha(canonical(original)),"baseline_ordinary_tree")
        audit["ordinary_before_sha256"]=sha(canonical(original))
        need(a.compiler_ref and re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})",a.compiler_ref) and
             re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})",a.compiler_tree),"compiler_provenance")
        for selector,want in (("HEAD",a.compiler_ref),("HEAD^{tree}",a.compiler_tree)):
            rev=subprocess.run(["git","-C",str(a.repo),"rev-parse",selector],capture_output=True,check=True,timeout=15)
            need(rev.stdout.decode("ascii").strip()==want,"compiler_checkout_pin")
        clean=subprocess.run(["git","-C",str(a.repo),"diff","--quiet","HEAD","--"],check=False,timeout=20)
        need(clean.returncode==0,"compiler_checkout_clean")
        pin(a.repo/"Cargo.lock","43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737")
        pin(a.igata_bin,a.compiler_sha256);pin(a.verus,a.verus_sha256)
        audit["compiler"]={"source_commit":a.compiler_ref,"source_tree":a.compiler_tree,
                          "compiler_sha256":a.compiler_sha256,"verus_sha256":a.verus_sha256}
        identities={}; pins={}; bundles={}
        for export,(cn,idx,kind,slots,expected) in CASES.items():
            audit["last"]={"stage":"reconstruct","case":export};publish(a,audit)
            src,meta=pinned_origin(a,export);identities[export]=meta
            need(meta["ordinary"]==original,"original_tree_drift")
            module=a.out/export;module.mkdir()
            prod=module/"producer";prod.mkdir();file=prod/"producer.rs";file.write_bytes(src.encode())
            require=deps(a.origin/"source-model",["typed_control_spec"])
            solve(a,export,"producer",prod,file,[*require,"--crate-name",cn,"--export",cn+".vir","--compile","-o","lib"+cn+".rlib"],
                  expected,None,audit)
            bundle=module/"bundle";bundle.mkdir();bundles[export]=bundle
            for n in artifacts(export):shutil.copyfile((a.origin/"source-model" if n in SPEC else prod)/n,bundle/n)
            need(all(hfile(bundle/n)==meta["source_artifacts"][n] for n in SPEC),"reused_source_artifacts")
            put(bundle/"identity.json",{**meta,"proof_artifacts":{n:hfile(bundle/n) for n in artifacts(export)}})
            pins[export]=hfile(bundle/"identity.json");check_bundle(bundle,pins[export],export,a,meta)
            audit["identity"][export]={"pin":pins[export],"target":meta["target"],"body_sha256":meta["body"],
                "proof_source_sha256":meta["proof_source"],"artifacts":read(bundle/"identity.json")["proof_artifacts"],
                "lineage":meta["lineage"],"selected_input_body_sha256":meta["selected"]["body_sha256"]};publish(a,audit)
        for export,(cn,idx,kind,slots,expected) in CASES.items():
            module=a.out/export;meta=identities[export];bundle=bundles[export];pin_id=pins[export]
            other=next(k for k in CASES if k!=export)
            guards={}
            refusal("opposite_pin","external_pin",lambda:check_bundle(bundles[other],pin_id,export,a,meta),guards)
            refusal("opposite_self_consistent","requested_export",lambda:check_bundle(bundles[other],pins[other],export,a,meta),guards)
            with tempfile.TemporaryDirectory(dir=module,prefix="validation-") as td:
                td=Path(td)
                bad_wasm=td/"other-input.wasm"
                wasm=(a.origin/"input.wasm").read_bytes()
                bad_wasm.write_bytes(wasm[:-1]+bytes([wasm[-1]^1]))
                refusal("wrong_input","file_digest",lambda:check_bundle(bundle,pin_id,export,a,meta,input_file=bad_wasm),guards)
                false_guest=td/"other-guest";shutil.copytree(a.origin/"guest",false_guest)
                wrong=false_guest/"src"/"part0.rs"
                with wrong.open("ab") as dst:dst.write(b"\n// different ordinary artifact\n")
                refusal("wrong_ordinary_bytes","whole_guest",lambda:check_bundle(bundle,pin_id,export,a,meta,guest=false_guest),guards)
                for n in artifacts(export):
                    fake=td/n.replace(".","-");shutil.copytree(bundle,fake)
                    # Alters a private copy, never the verified original.
                    with (fake/n).open("r+b") as dst:
                        first=dst.read(1);need(len(first)==1,"empty_artifact")
                        dst.seek(0);dst.write(bytes([first[0]^1]))
                    refusal("corrupt_"+n,"file_digest",lambda:check_bundle(fake,pin_id,export,a,meta),guards)
                fake=td/"source-present";shutil.copytree(bundle,fake);(fake/"producer.rs").write_text("// unexpected producer source\n")
                refusal("source_in_bundle","bundle_inventory",lambda:check_bundle(fake,pin_id,export,a,meta),guards)
                for field,bad in [("target",1-idx),("row","wrong_table_entry"),("body","0"*64),("proof_source","0"*64)]:
                    fake=td/("wrong-"+field);shutil.copytree(bundle,fake)
                    doc=read(fake/"identity.json");doc[field]=bad;put(fake/"identity.json",doc);badpin=hfile(fake/"identity.json")
                    refusal("self_consistent_wrong_"+field,"artifact_tuple",lambda:check_bundle(fake,badpin,export,a,meta),guards)
            check_bundle(bundle,pin_id,export,a,meta)
            audit["controls"][export]=guards;publish(a,audit)
            client=module/"client";client.mkdir(); inputs=client/"imports";shutil.copytree(bundle,inputs)
            # No producer source, ordinary runtime source, or independent spec source is compiled into this consumer.
            # Names and metadata are all checked on the exact material passed to --import/--extern.
            available=cases(export);allowed={"imports"}
            for label,(source,marker) in available.items():
                check_bundle(inputs,pin_id,export,a,meta)
                file=client/(label+".rs");file.write_text(source);allowed.add(file.name)
                need(set(p.name for p in client.iterdir())==allowed,"consumer_source_inventory")
                solve(a,export,label,client,file,["-L","dependency="+str(inputs),*deps(inputs,["typed_control_spec",cn])],2,marker,audit)
                need(set(p.name for p in client.iterdir())==allowed,"consumer_build_output")
            check_bundle(inputs,pin_id,export,a,meta)
        pin(a.igata_bin,a.compiler_sha256);pin(a.verus,a.verus_sha256)
        need(ordinary_tree(a.origin/"guest")==original,"ordinary_after")
        audit["ordinary_after_proofs_sha256"]=sha(canonical(original))
        need(len(audit["stages"])==10 and len(audit["controls"])==2 and
             all(len(v)==13 for v in audit["controls"].values()),"stage_inventory")
        audit["status"]="verified_two_fresh_source_free_control_exports"
        audit["scope"]="Two separate fresh modeled APIs; no cross-runtime sequential composition, native polling or general compiler proof. Ordinary Cargo acceptance is a separate required stage."
        publish(a,audit);emit("CFG_PROOFS_ACCEPTED",{"stages":10,"guards":26,"ordinary":audit["ordinary_after_proofs_sha256"]})
    except BaseException as ex:
        audit["failure"]=str(ex) if isinstance(ex,Refused) else type(ex).__name__
        publish(a,audit);emit("CFG_PROOFS_FAILED",{"stage":audit["last"],"reason":audit["failure"]});raise

def ordinary(a):
    st=read(a.result);need(st["status"]=="verified_two_fresh_source_free_control_exports","proof_stage")
    baseline=read(a.baseline_inventory);now=ordinary_tree(a.origin/"guest")
    need(now==baseline["files"] and sha(canonical(now))==baseline["sha256"]==
         st["ordinary_before_sha256"]==st["ordinary_after_proofs_sha256"],"ordinary_full_tree")
    o=read(a.origin/"ordinary-evidence.json")
    need(o["exit"]==0 and o["cases"]=={"Pick":55,"RepeatUntilZero":273} and o["total_cases"]==328 and
         o["ordinary_tree_packages"]==["typed-control-consumer","igata-guest"] and o["fresh_explicit_scratch_target"] is True,
         "ordinary_inventory")
    pin(a.origin/"ordinary-run.log",o["ordinary_log_sha256"])
    pin(a.origin/"ordinary-tree.log",o["ordinary_tree_sha256"])
    for path,field in [("Cargo.toml","consumer_manifest_sha256"),("Cargo.lock","consumer_lock_sha256"),("src/main.rs","consumer_source_sha256")]:
        pin(a.origin/"ordinary-consumer"/path,o[field])
    need(o["ordinary_generated_hashes"]=={n:now[n] for n in ("src/part0.rs","src/lib.rs","src/runtime.rs","Cargo.toml")},"ordinary_source_pin")
    need(not a.out.exists(),"out_exists")
    put(a.out,{"status":"verified_fresh_ordinary_with_two_control_sidecars","cases":o["cases"],
               "ordinary_graph":o["ordinary_tree_packages"],"whole_files":len(now),"whole_tree_sha256":baseline["sha256"],
               "proof_receipt_sha256":hfile(a.result),"ordinary_receipt_sha256":hfile(a.origin/"ordinary-evidence.json"),
               "normal_build_includes_proof_artifacts":False,"whole_native_binary_on_off_comparison":"not_performed"})
    emit("CFG_ORDINARY_ACCEPTED",{"calls":328,"whole_tree":baseline["sha256"],"receipt":hfile(a.out)})
def mock_identity_controls(hexfile):
    # All proof bytes here are synthetic; the full checker is exercised without
    # creating proof exports, temporary bundle files, or compiling a consumer.
    import io
    from pathlib import PurePosixPath
    from types import SimpleNamespace
    class Mem:
        def __init__(self,name,fs):self.key=PurePosixPath(name);self.fs=fs
        def __truediv__(self,name):return Mem(self.key/name,self.fs)
        def __lt__(self,other):return self.key<other.key
        @property
        def name(self):return self.key.name
        def relative_to(self,other):return self.key.relative_to(other.key)
        def is_file(self):return isinstance(self.fs.get(self.key),bytes)
        def is_symlink(self):return False
        def is_dir(self):return not self.is_file() and any(self.key in k.parents for k in self.fs)
        def stat(self):return SimpleNamespace(st_size=len(self.read_bytes()))
        def read_bytes(self):return self.fs[self.key]
        def open(self,mode):
            need(mode=="rb","synthetic_open")
            return io.BytesIO(self.read_bytes())
        def rglob(self,pattern):
            need(pattern=="*","synthetic_glob")
            paths=set()
            for k in self.fs:
                if self.key in k.parents:
                    paths.add(k);paths.update(p for p in k.parents if self.key in p.parents)
            return [Mem(p,self.fs) for p in sorted(paths)]
        def iterdir(self):return [p for p in self.rglob("*") if p.key.parent==self.key]
    pin(hexfile,"7d9d4328065548db683c225f56ff479c01d0491c3c79d241ce058b0ef2dd6234")
    fs={};root=Mem("/",fs)
    origin=root/"origin";args=SimpleNamespace(origin=origin);guest=origin/"guest"
    def setfile(p,data):fs[p.key]=data
    wasm=bytes.fromhex(hexfile.read_bytes().decode("ascii"));need(len(wasm)==109 and sha(wasm)==INPUT,"input_pin")
    setfile(origin/"input.wasm",wasm)
    for n in ("Cargo.toml","src/lib.rs","src/part0.rs","src/runtime.rs","src/mock.rs"):setfile(guest/n,n.encode())
    tree=ordinary_tree(guest); base={};bundle={};pins={}
    for name,(cn,idx,kind,slots,_) in CASES.items():
        b=root/name;bundle[name]=b
        for n in artifacts(name):setfile(b/n,("MOCK:"+n).encode())
        meta={"selected":{"export":name},"row":"mock-"+name,"target":idx,"ordinary":tree,
              "source_artifacts":{n:hfile(b/n) for n in SPEC},"body":sha(("mock-body-"+name).encode()),
              "proof_source":sha(("mock-source-"+name).encode())};base[name]=meta
        doc={**meta,"proof_artifacts":{n:hfile(b/n) for n in artifacts(name)}}
        setfile(b/"identity.json",canonical(doc));pins[name]=hfile(b/"identity.json")
    count=0
    for name in CASES:
        other=next(k for k in CASES if k!=name);b=bundle[name];m=base[name]
        expected=pins[name];check_bundle(b,expected,name,args,m);obs={}
        refusal("opposite_pin","external_pin",lambda:check_bundle(bundle[other],expected,name,args,m),obs)
        refusal("opposite_id","requested_export",lambda:check_bundle(bundle[other],pins[other],name,args,m),obs)
        cp=root/"bad-input";setfile(cp,wasm+b"X")
        refusal("input","file_digest",lambda:check_bundle(b,expected,name,args,m,input_file=cp),obs)
        f=guest/"src/mock.rs";original=f.read_bytes();setfile(f,b"changed")
        refusal("ordinary","whole_guest",lambda:check_bundle(b,expected,name,args,m),obs);setfile(f,original)
        for n in artifacts(name):
            f=b/n;original=f.read_bytes();setfile(f,original+b"MUT")
            refusal("wrong_"+n,"file_digest",lambda:check_bundle(b,expected,name,args,m),obs);setfile(f,original)
        extra=b/"producer.rs";setfile(extra,b"mock unexpected")
        refusal("leaked","bundle_inventory",lambda:check_bundle(b,expected,name,args,m),obs);del fs[extra.key]
        f=b/"identity.json";orig=f.read_bytes()
        for k,v in (("row","x"),("target",-1),("body","0"*64),("proof_source","0"*64)):
            doc=read(f);doc[k]=v;setfile(f,canonical(doc));bad=hfile(f)
            refusal(k,"artifact_tuple",lambda:check_bundle(b,bad,name,args,m),obs);setfile(f,orig)
        check_bundle(b,expected,name,args,m);need(len(obs)==13,"synthetic_guard_inventory");count+=len(obs)
    return {"positive":2,"adverse_refusals":count,"actual_bundle_import":False}

def self_test(hexfile):
    counted=0;refused=0
    for e in CASES:
        material=cases(e)
        for label,(src,marker) in material.items():
            file=label+".rs"
            if marker:
                line,claim=marker;col=src.splitlines()[line-1].index(claim)+1
                text=(f"error: postcondition not satisfied\n  --> {file}:{line}:{col}\n   |\n {line} | {claim}\n"
                      "   | ^ failed this postcondition\n\nverification results:: 1 verified, 1 errors\n"
                      "error: aborting due to 1 previous error\n").encode()
                code=1
            else: text=b"verification results:: 2 verified, 0 errors\n";code=0
            classify(text,code,file,src,2,marker);counted+=1
            def rejected(data,rc,fn):
                try:classify(data,rc,fn,src,2,marker)
                except Refused:return 1
                raise Refused("synthetic_false_accept")
            for data,rc,fn in [(text,1-code,file),(text+b"note: unrelated\n",code,file),
                               (b"warning: unrelated\n"+text,code,file),(b"note: resource limit exceeded\n"+text,code,file),
                               (text.replace(b"verification results:: ",b"verification results:: 9"),code,file)]:
                refused+=rejected(data,rc,fn)
            if marker:
                refused+=rejected(text,code,"adjacent.rs")
                refused+=rejected(text.replace(f":{line}:{col}".encode(),f":{line+1}:{col}".encode()),code,file)
                refused+=rejected(text.replace(b"postcondition not satisfied",b"assertion failed"),code,file)
                refused+=rejected(text.replace(claim.encode(),b"true,"),code,file)
    mocked=mock_identity_controls(hexfile)
    template_sha={e:hfile(MATERIAL/t) for e,t in TEMPLATES.items()}
    emit("CFG_SOURCE_CHECK",{"mock_cases":counted,"adverse_refusals":refused,"templates":template_sha,"identity_checks":mocked,
              "ordinary_or_proof_run":False})
def main():
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="mode",required=True)
    x=sub.add_parser("self-test");x.add_argument("--input-hex",required=True,type=Path)
    s=sub.add_parser("inventory");s.add_argument("--guest",type=Path,required=True);s.add_argument("--out",type=Path,required=True)
    q=sub.add_parser("prove")
    for n in ("repo","igata-bin","origin","failure","frame","baseline-inventory","verus","out"):
        q.add_argument("--"+n,type=Path,required=True)
    for n in ("compiler-ref","compiler-tree","compiler-sha256","verus-sha256"):q.add_argument("--"+n,required=True)
    q.add_argument("--timeout",type=int,default=120)
    t=sub.add_parser("check-ordinary")
    for n in ("origin","result","baseline-inventory","out"):t.add_argument("--"+n,type=Path,required=True)
    a=p.parse_args()
    try:
        for k,v in vars(a).items():
            if isinstance(v,Path):
                need(not v.is_symlink(),"argument_symlink")
                setattr(a,k,v.absolute())
        if a.mode=="self-test":self_test(a.input_hex)
        elif a.mode=="inventory":
            need(not a.out.exists(),"out_exists")
            files=ordinary_tree(a.guest);put(a.out,{"schema":1,"sha256":sha(canonical(files)),"files":files})
            emit("CFG_BASELINE_INVENTORY",{"files":len(files),"manifest":hfile(a.out)})
        elif a.mode=="check-ordinary":ordinary(a)
        else:
            need(1<=a.timeout<=180,"solver_timeout_argument")
            # The immutable checkout and candidates are verified by the parent job. No network/fallback.
            verdir=a.repo/"verification"
            need(verdir.is_dir() and not verdir.is_symlink(),"verification_dir")
            pin(verdir/"wasm_semantics.rs",SEM);pin(verdir/"wasm_branch_constants.rs",BRANCH)
            pin(verdir/"typed_control_demo.wasm.hex","7d9d4328065548db683c225f56ff479c01d0491c3c79d241ce058b0ef2dd6234")
            sys.path.insert(0,str(verdir))
            proof_job(a)
        return 0
    except Refused as ex:emit("CFG_REFUSED",{"code":str(ex)});return 1
    except (Exception,KeyboardInterrupt) as ex:emit("CFG_REFUSED",{"code":type(ex).__name__});return 1
if __name__=="__main__":raise SystemExit(main())
