#!/usr/bin/env python3
"""Negative shape controls use extracted fragment bytes; stale profile runs the genuine-input gate."""
import argparse
import tempfile
from pathlib import Path
from generate_w03_discriminant import annotate, generate, LIB, HERE

def exact_failure(case, expected, action):
    try:
        action()
    except ValueError as err:
        if str(err)!=expected:
            raise ValueError(case+": unexpected rejection") from err
        return case
    raise AssertionError(case+": unexpected acceptance")

def checks(guest,receipt,scratch):
    raw=(HERE/"w03_discriminant_actual.rs.txt").read_bytes()
    cases=[
        ("changed_input_type","unsupported signature or control-flow shape",
         raw.replace(b"n: usize",b"n: u64",1)),
        ("extra_body_statement","unsupported signature or control-flow shape",
         raw.replace(b"    if n ",b"    let _unused = n;\n    if n ",1)),
        ("changed_threshold","unsupported cardinality policy",raw.replace(b"<= 256",b"<= 255",1)),
        ("extra_function","unsupported signature or control-flow shape",raw+b"fn extra() {}\n"),
        ("different_identifier_same_shape","unsupported fragment identity",
         raw.replace(b"(n: usize)",b"(k: usize)").replace(b"if n <=",b"if k <=")),
    ]
    passed=[]
    out=scratch/"must-not-exist"
    passed.append(exact_failure("stale_emitted_identity","unsupported emission identity",
                  lambda:generate(guest,"0"*64,out,receipt)))
    if out.exists(): raise AssertionError("stale identity created output")
    for name,reason,b in cases:
        passed.append(exact_failure(name,reason,lambda:annotate(b)))
    return passed

def bundle_checks(bundle, identity, scratch):
    import bundle_w03_discriminant as pkg
    from shutil import copytree
    bad=scratch/"test-bundle";copytree(bundle,bad)
    passed=[]
    def reject(name,reason,provided):
        out=scratch/name
        passed.append(exact_failure(name,reason,lambda:pkg.hydrate(bad,provided,out)))
        if out.exists():raise AssertionError(name+": rejected bundle created consumer")
    reject("stale_bundle_identity","stale proof identity","0"*64)
    vir=bad/pkg.FILES[0];old=vir.read_bytes()
    vir.write_bytes(bytes([old[0]^1])+old[1:])
    reject("modified_vir","modified proof artifact",identity);vir.write_bytes(old)
    extra=bad/"unexpected.rs";extra.write_text("not a producer")
    reject("extra_source","unexpected bundle contents",identity);extra.unlink()
    mf=bad/"proof-package.json";r=pkg.json.loads(mf.read_bytes());r["producer_sha256"]="0"*64
    mf.write_text(pkg.json.dumps(r,indent=2)+"\n")
    reject("different_producer_with_own_digest","wrong producer profile",pkg.sha(mf))
    return passed

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--guest",required=True,type=Path)
    ap.add_argument("--receipt",type=Path)
    ap.add_argument("--scratch-parent",required=True,type=Path)
    ap.add_argument("--bundle",type=Path);ap.add_argument("--identity")
    a=ap.parse_args()
    if bool(a.bundle) != bool(a.identity): ap.error("--bundle and --identity go together")
    with tempfile.TemporaryDirectory(prefix="w03-shape-",dir=a.scratch_parent) as d:
        results=checks(a.guest,a.receipt,Path(d))
        if a.bundle:results+=bundle_checks(a.bundle,a.identity,Path(d))
        for case in results:print(case+": expected rejection")
