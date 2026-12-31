#!/usr/bin/env python3
"""Strict independent Loom schedule and actual notify extraction evidence."""
from __future__ import annotations
import argparse,hashlib,json,os,pathlib,re,subprocess,tomllib
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parent.parent
LOCKED_LOOM="0.7.3"
LOCKED_CHECKSUM="f1611ddbf89dc6ae42cfbd51fc207836140130257646eab8d6d2fb16577db2d2"
TESTS=("deliberate_wrong_count_rejected","notification_selects_requested_count_and_address",
       "registered_waiter_not_lost_between_check_and_wait")
SIGNATURE="fn notify(&mut self, pos: usize, count: u64) -> u64"
COUNT="queue.len().min(count as u32 as usize)"

def sha(data):return hashlib.sha256(data).hexdigest()
def file_sha(p):return sha(p.read_bytes())

def extract_notify(source):
    if source.count(SIGNATURE)!=1:raise ValueError("unexpected actual notify signature")
    start=source.index(SIGNATURE);begin=source.index("{",start)
    depth=0
    for i in range(begin,len(source)):
        if source[i]=="{":depth+=1
        elif source[i]=="}":
            depth-=1
            if depth==0:
                body=source[start:i+1]
                if body.count(COUNT)!=1:raise ValueError("unknown deliberate wrong count target")
                return body
    raise ValueError("unbalanced actual notify body")

def expected_extraction(source):
    actual=extract_notify(source)
    wrong=actual.replace("fn notify(","fn notify_wrong(",1).replace(COUNT,"queue.len().min(0)",1)
    return actual,f"impl Shared {{ {actual} }}\nimpl Shared {{ #[allow(unused_variables)] {wrong} }}\n"

def parse_results(exit_code,output):
    if exit_code!=0:raise ValueError("Loom test command failed")
    if len(re.findall(r"(?m)^running 3 tests\s*$",output))!=1:raise ValueError("expected exactly three Loom tests")
    if len(re.findall(r"(?m)^test result: ok\. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;",output))!=1:
        raise ValueError("missing complete successful Loom test result")
    headers=list(re.finditer(r"(?m)^test model::([A-Za-z_][A-Za-z0-9_]*)( - should panic)? \.\.\.\s*",output))
    if sorted(h.group(1) for h in headers)!=sorted(TESTS):raise ValueError("wrong Loom test inventory")
    summary=re.search(r"(?m)^test result: ok\. 3 passed;",output)
    for i,h in enumerate(headers):
        end=headers[i+1].start() if i+1<len(headers) else summary.start()
        block=output[h.end():end].strip()
        if h.group(1)=="deliberate_wrong_count_rejected":
            if not h.group(2) or "thread 'model::deliberate_wrong_count_rejected'" not in block or "notification count mismatch" not in block or not re.search(r"(?m)^\s*left:\s*0\s*$",block) or not re.search(r"(?m)^\s*right:\s*1\s*$",block) or not block.endswith("ok"):
                raise ValueError("negative did not panic for the intended count mismatch")
            if len(re.findall(r"panicked at ",block))!=1:raise ValueError("unexpected additional negative panic")
        elif h.group(2) or block!="ok":raise ValueError("positive Loom test not cleanly passed")
    return {"positive_passed":2,"negative_expected_rejection":1,"tests":list(TESTS),"cargo_exit":0}

def lock_identity():
    manifest=tomllib.loads((HERE/"Cargo.toml").read_text())
    if manifest.get("dependencies") or manifest.get("dev-dependencies")!={"loom":"="+LOCKED_LOOM} or "workspace" not in manifest:
        raise ValueError("Loom must remain an isolated proof-only dev dependency")
    lock=tomllib.loads((HERE/"Cargo.lock").read_text())
    versions=[p for p in lock["package"] if p["name"]=="loom"]
    if len(versions)!=1 or versions[0]["version"]!=LOCKED_LOOM or versions[0]["checksum"]!=LOCKED_CHECKSUM:
        raise ValueError("locked Loom package version/checksum mismatch")
    registry=[p for p in lock["package"] if p.get("source","").startswith("registry+")]
    if not registry or any(not re.fullmatch(r"[0-9a-f]{64}",p.get("checksum","")) for p in registry):
        raise ValueError("unverified registry package in lock")
    return {"loom_version":LOCKED_LOOM,"loom_registry_checksum":LOCKED_CHECKSUM,"locked_registry_packages":len(registry),
            "lock_sha256":file_sha(HERE/"Cargo.lock"),"manifest_sha256":file_sha(HERE/"Cargo.toml")}

def put(path,data):
    path.write_text(json.dumps(data,indent=2)+"\n")

def run(a):
    out=a.output.resolve();target=a.target.resolve();out.mkdir(parents=True,exist_ok=False)
    if target.exists():raise ValueError("Loom actual target must be fresh")
    source=ROOT/"src/threads.rs";before=source.read_bytes()
    actual,expected=expected_extraction(before.decode())
    lock=lock_identity()
    tools={n:subprocess.check_output(cmd,text=True).strip() for n,cmd in
           [("cargo",[a.cargo,"--version"]),("rustc",[a.rustc,"--version","--verbose"]),("mold",[a.mold,"--version"])]}
    receipt={"status":"unverified","source_revision":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
        "actual_threads_sha256":sha(before),"actual_notify_method_sha256":sha(actual.encode()),"build_script_sha256":file_sha(HERE/"build.rs"),
        "model_source_sha256":file_sha(HERE/"src/lib.rs"),**lock,"tool_versions":tools,
        "bounds":{"max_threads":3,"max_branches_per_permutation":1000,"max_permutations":None,
            "preemption_bound":None,"max_duration":None,"checkpoint_file":None,"expect_explicit_explore":False},
        "scope":"real extracted notify method; bounded three-thread Loom synchronization projection with pre-registered waiter; no native registration/cancellation/deadline or all-C11 refinement"}
    put(out/"receipt.json",receipt)
    env=dict(os.environ,CARGO_TARGET_DIR=str(target),CARGO_BUILD_JOBS="1",CARGO_INCREMENTAL="0")
    # Do not permit ambient Loom variables to silently truncate the
    # explored model. Source pins its own declared search bounds.
    env={k:v for k,v in env.items() if not k.startswith("LOOM_")}
    cmd=[a.cargo,"test","--manifest-path",str(HERE/"Cargo.toml"),"--locked","--offline","--","--nocapture","--test-threads=1"]
    try:
        p=subprocess.run(cmd,cwd=ROOT,env=env,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=a.timeout)
        raw=p.stdout;exit_code=p.returncode
    except subprocess.TimeoutExpired as exc:
        raw=exc.stdout or "";raw=raw.decode(errors="replace") if isinstance(raw,bytes) else raw
        (out/"cargo-test.log").write_text(raw);receipt.update(status="timeout",raw_log_sha256=sha(raw.encode()))
        put(out/"receipt.json",receipt);raise RuntimeError("Loom timeout is not verification")
    (out/"cargo-test.log").write_text(raw);print(raw,end="")
    receipt["raw_log_sha256"]=sha(raw.encode());receipt["observed_cargo_exit"]=exit_code;put(out/"receipt.json",receipt)
    observed=parse_results(exit_code,raw)
    candidates=list(target.rglob("actual_notify.rs"))
    if len(candidates)!=1 or candidates[0].read_bytes()!=expected.encode():
        raise RuntimeError("actual generated Loom extraction differs from production notify method")
    actual_bytes=candidates[0].read_bytes()
    if (source.read_bytes()!=before or lock_identity()!=lock or file_sha(HERE/"build.rs")!=receipt["build_script_sha256"]
        or file_sha(HERE/"src/lib.rs")!=receipt["model_source_sha256"]):raise RuntimeError("source or locked dependency identity changed")
    (out/"actual_notify.rs").write_bytes(actual_bytes)
    receipt.update(status="verified_bounded_loom_notify",exact_extraction_sha256=sha(actual_bytes),results=observed)
    put(out/"receipt.json",receipt);print(json.dumps(receipt,indent=2))

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--output",type=pathlib.Path,required=True);p.add_argument("--target",type=pathlib.Path,required=True)
    p.add_argument("--cargo",default="cargo");p.add_argument("--rustc",default="rustc");p.add_argument("--mold",default="mold")
    p.add_argument("--timeout",type=int,default=240);run(p.parse_args())
if __name__=="__main__":main()
