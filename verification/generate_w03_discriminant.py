#!/usr/bin/env python3
"""Generate a verification-only producer for one pinned historical emitted helper."""
import argparse
import hashlib
import json
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
ORIGIN = "78cc69332219a52e561e3eb8e4fe74cc29798f3b30c0161145799deeb81ad40f"
LIB = "943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84"
FRAGMENT = "6c4fc9ae6487d0f0b1fc9c2114ce3d54a204c8bb18ce8b6f83bff7af62efe22d"
CRATE = "igata_w03_tag_proof"

def digest(data):
    return hashlib.sha256(data).hexdigest()

def need(value, msg):
    if not value:
        raise ValueError(msg)

# A deliberately narrow grammar, not a general Rust parser. Parse the actual signature,
# predicate variable, two numeric bounds and three return arms; consume the entire fragment.
SHAPE = re.compile(
    rb"fn (?P<name>discriminant)\((?P<arg>[A-Za-z_][A-Za-z0-9_]*): (?P<argty>usize)\) -> (?P<ret>usize) \{\n"
    rb"    if (?P=arg) <= (?P<low>[0-9]+) \{\n        (?P<a>[0-9]+)\n"
    rb"    \} else if (?P=arg) <= (?P<high>[0-9]+) \{\n        (?P<b>[0-9]+)\n"
    rb"    \} else \{\n        (?P<c>[0-9]+)\n    \}\n\}\n"
)

# The independent capacity rule is not inferred from observed output or a CFG's returns.
POLICY = """pub open spec fn tag_capacity(w: usize) -> nat {
    if w==1 {256} else if w==2 {65536} else if w==4 {4294967296} else {0}
}
pub open spec fn permitted(n:usize,w:usize) -> bool {
    (w==1 || w==2 || w==4)
      && (n as nat<=4294967296 ==> n as nat<=tag_capacity(w))
      && (n as nat>4294967296 ==> w==4)
      && (w>=2 ==> n as nat>tag_capacity(1))
      && (w==4 ==> n as nat>tag_capacity(2))
      && (forall|j:usize| (j==1||j==2||j==4) && j<w ==> n as nat>tag_capacity(j))
}
pub proof fn classify(n:usize,w:usize)
    requires permitted(n,w),
    ensures w==(if n<=256 {1usize} else if n<=65536 {2usize} else {4usize}),
{}
"""

def annotate(raw):
    match = SHAPE.fullmatch(raw)
    need(match is not None, "unsupported signature or control-flow shape")
    arms = [int(match[k]) for k in ("low", "high", "a", "b", "c")]
    need(arms == [256, 65536, 1, 2, 4], "unsupported cardinality policy")
    need(digest(raw) == FRAGMENT, "unsupported fragment identity")
    arg = match["arg"]
    start, end = match.span("ret")
    insert1 = b"(w: "
    insert2 = b")\n    requires true,\n    ensures permitted(" + arg + b",w),\n"
    modified = raw[:start] + insert1 + raw[start:end] + insert2 + raw[end:]
    need(modified.replace(insert1,b"",1).replace(insert2,b"",1) == raw, "non-erasing overlay")
    # The public wrapper exists only in the proof producer, not in the ordinary generated crate.
    wrapper = (b"pub fn verified_tag_width(n:usize) -> (w:usize)\n"
               b"    requires true,\n    ensures permitted(n,w),\n"
               b"{ " + match["name"] + b"(n) }\n")
    source = b"use vstd::prelude::*;\nverus! {\n" + POLICY.encode() + modified + wrapper + b"}\n"
    return source, {"function":match["name"].decode(),"argument":arg.decode(),"argument_type":"usize",
                    "result_type":match["ret"].decode(),"ordered_bounds":arms[:2],"returns":arms[2:],
                    "requires":"true (total on all usize)","ensures":"independent capacity policy",
                    "erases_to_fragment_sha256":FRAGMENT}

def generate(guest, expected, out, receipt_path=None):
    need(expected == LIB, "unsupported emission identity")
    need(guest.is_dir() and not guest.is_symlink(), "missing genuine guest directory")
    need(not out.exists() and not out.is_symlink(), "output must be new")
    g, dest = guest.resolve(), out.resolve()
    need(g != dest and g not in dest.parents and dest not in g.parents, "output would overlap source")
    origin_data = (HERE/"w03_discriminant_origin.json").read_bytes()
    need(digest(origin_data)==ORIGIN, "unrecognized origin profile")
    origin=json.loads(origin_data)
    receipt_data=(receipt_path or HERE.parent/origin["receipt_path"]).read_bytes()
    need(digest(receipt_data)==origin["receipt_sha256"], "unrecognized historical receipt")
    record=json.loads(receipt_data)
    files=record["original_generated_files"]
    expected_files={**files,"Cargo.lock":record["cargo_lock_sha256"],"src/main.rs":record["downstream_driver_sha256"]}
    entries=list(g.rglob("*"))
    need(not any(x.is_symlink() for x in entries), "symlink in evidence input")
    observed={x.relative_to(g).as_posix():digest(x.read_bytes()) for x in entries if x.is_file()}
    need(files==origin["actual_emitted_manifest"] and observed==expected_files and observed.get("src/lib.rs")==expected,
         "unsupported emitted tree or consumer")
    spec=origin["fragment"]
    actual=(g/"src/lib.rs").read_bytes()
    raw=actual[spec["start"]:spec["end_exclusive"]]
    need(actual.count(raw)==1 and digest(raw)==spec["sha256"], "emitted fragment range mismatch")
    producer, plan = annotate(raw)
    plan.update(profile="historical W03 only", crate=CRATE, wasm_text_sha256=record["input_sha256"],
                compiler_sha256=record["compiler_binary_sha256"], emitted_lib_sha256=expected,
                producer_sha256=digest(producer), ordinary_crate_modified=False)
    # No output exists until the entire input and independently specified shape have been accepted.
    out.mkdir()
    (out/"producer.rs").write_bytes(producer)
    (out/"plan.json").write_text(json.dumps(plan,indent=2)+"\n")
    return plan

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--guest",required=True,type=Path)
    ap.add_argument("--expected-lib-sha256",required=True)
    ap.add_argument("--out",required=True,type=Path)
    ap.add_argument("--receipt",type=Path)
    a=ap.parse_args()
    pr=generate(a.guest,a.expected_lib_sha256,a.out,a.receipt)
    print("Prepared proof producer",pr["producer_sha256"])
