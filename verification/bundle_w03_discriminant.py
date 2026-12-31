#!/usr/bin/env python3
"""Bundle/exported proof artifact hygiene; no verification or trust in unpinned metadata is implied."""
import argparse
import hashlib
import json
from pathlib import Path
from shutil import copyfile

HERE=Path(__file__).resolve().parent
CRATE="igata_w03_tag_proof"
ORIGIN="78cc69332219a52e561e3eb8e4fe74cc29798f3b30c0161145799deeb81ad40f"
LIB="943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84"
PRODUCER="9566b267e1815a2e55499a89702de3eaf464ec1156db89f97929cfb053492d0f"
WAT="f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da"
COMPILER="857ebf38f57307fec4c620a89bb443563279f35fe747cfd1309aaed11078fded"
FILES=(CRATE+".vir","lib"+CRATE+".rlib")
CLIENTS=("w03_discriminant_sidecar_consumer.rs","w03_discriminant_sidecar_consumer_negative.rs")

def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()

def need(value,msg):
    if not value: raise ValueError(msg)

def fresh(src,out):
    s,d=src.resolve(),out.resolve()
    need(not out.exists() and not out.is_symlink() and d!=s and s not in d.parents and d not in s.parents,
         "destination must be new and separate")

def pack(producer,out):
    fresh(producer,out)
    plan=json.loads((producer/"plan.json").read_text())
    need(plan["crate"]==CRATE and plan["emitted_lib_sha256"]==LIB and
         plan["wasm_text_sha256"]==WAT and plan["compiler_sha256"]==COMPILER and
         plan["producer_sha256"]==PRODUCER==sha(producer/"producer.rs"),"unrecognized producer")
    need(all((producer/n).is_file() and not (producer/n).is_symlink() for n in FILES),"missing exports")
    identity={"schema":1,"crate":CRATE,"origin_sha256":ORIGIN,
              "generated_lib_sha256":LIB,"producer_sha256":plan["producer_sha256"],
              "wasm_text_sha256":plan["wasm_text_sha256"],
              "artifacts":{n:sha(producer/n) for n in FILES}}
    out.mkdir()
    for n in FILES:copyfile(producer/n,out/n)
    (out/"proof-package.json").write_text(json.dumps(identity,indent=2)+"\n")
    return sha(out/"proof-package.json")

def hydrate(bundle,identity,out):
    fresh(bundle,out)
    need(bundle.is_dir() and not bundle.is_symlink(),"missing bundle")
    need({p.name for p in bundle.iterdir()}=={*FILES,"proof-package.json"} and
         all(p.is_file() and not p.is_symlink() for p in bundle.iterdir()),"unexpected bundle contents")
    manifest=bundle/"proof-package.json"
    need(len(identity)==64 and sha(manifest)==identity,"stale proof identity")
    r=json.loads(manifest.read_text())
    need(r["schema"]==1 and r["crate"]==CRATE and r["origin_sha256"]==ORIGIN and
         r["generated_lib_sha256"]==LIB and r["wasm_text_sha256"]==WAT and
         r["producer_sha256"]==PRODUCER,"wrong producer profile")
    need(r["artifacts"]=={n:sha(bundle/n) for n in FILES},"modified proof artifact")
    need(all((HERE/n).is_file() for n in CLIENTS),"missing independent consumer sources")
    out.mkdir()
    for n in FILES:copyfile(bundle/n,out/n)
    for n in CLIENTS:copyfile(HERE/n,out/n)
    need({p.name for p in out.iterdir()}=={*FILES,*CLIENTS},"consumer not isolated")
    return r

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    sub=ap.add_subparsers(dest="cmd",required=True)
    a=sub.add_parser("pack");a.add_argument("producer",type=Path);a.add_argument("out",type=Path)
    a=sub.add_parser("hydrate");a.add_argument("bundle",type=Path);a.add_argument("identity");a.add_argument("out",type=Path)
    a=ap.parse_args()
    if a.cmd=="pack":print(pack(a.producer,a.out))
    else:hydrate(a.bundle,a.identity,a.out);print("checked source-free consumer")
