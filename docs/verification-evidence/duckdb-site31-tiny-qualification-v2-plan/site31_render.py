#!/usr/bin/env python3
"""Exact tiny source-only insertion, independent of any giant fixture."""
import hashlib,re
PLAIN_SHA='a5cec8b3db76012958aa74b7346273948fd8957d5c83e39c162d0f66ac2d72e7'
HELPER_SHA='4a3d31e60e8843815bb01da846239ec006a2546c5f30fddc1ed654b20af59419'
GENERATED_SHA='4bb2fde07e1dd1ca9643cd68cb0b0b3a9982741e772b8dc7ca206b00bc25b777'
EXPRS=('vm.invoke("bulk", &[])','vm.invoke("pair", &[u32::MAX as u64])','vm.invoke("indirect", &[2])')
ANCHOR=b'use igata_guest::{Instance, Limits, Trap};\n'
def sha(b):return hashlib.sha256(b).hexdigest()
def require(ok,reason):
    if not ok:raise ValueError(reason)
def once(raw,old,new):
    require(raw.count(old)==1,'unique_insertion')
    return raw.replace(old,new,1)
def render(plain,helper):
    require(type(plain) is bytes and type(helper) is bytes and sha(plain)==PLAIN_SHA and sha(helper)==HELPER_SHA,'source_digest')
    generated=once(plain,ANCHOR,ANCHOR+b'\n'+helper)
    def wrapped(ex):return b'igata_site31_observe!('+ex+b')'
    for ex in EXPRS:
        ex=ex.encode();generated=once(generated,ex,wrapped(ex))
    restored=once(generated,b'\n'+helper,b'')
    for ex in EXPRS:
        ex=ex.encode();restored=once(restored,wrapped(ex),ex)
    require(restored==plain and sha(generated)==GENERATED_SHA,'exact_erasure')
    def inventory(raw):
        return (raw.count(b'.invoke('),len(re.findall(rb'\b(?:assert|assert_eq)!\(',raw)),raw.count(b'.unwrap()'),len(re.findall(rb'\bpanic!\(',raw)))
    require(inventory(plain)==inventory(generated)==(3,7,0,1),'operation_inventory')
    return generated
