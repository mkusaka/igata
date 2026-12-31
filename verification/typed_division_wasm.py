#!/usr/bin/env python3
"""Independent narrow Wasm binary decoder for directly exported integer division/remainder."""
from __future__ import annotations
from typed_scalar_wasm import Reader,UnsupportedWasm,MAX_MODULE_BYTES,MAGIC,ScalarFunction,sha
# Official Wasm Core opcodes; signed remainder deliberately excluded.
OPCODES={0x6d:(32,"i32_div_s"),0x6e:(32,"i32_div_u"),0x70:(32,"i32_rem_u"),0x7f:(64,"i64_div_s"),0x80:(64,"i64_div_u"),0x82:(64,"i64_rem_u")}
def decode(data):
    if len(data)>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large for division proof cut")
    r=Reader(data)
    if r.take(8)!=MAGIC:raise UnsupportedWasm("unknown Wasm magic/version")
    sections={}
    for sid in (1,3,7,10):
        if r.byte()!=sid:raise UnsupportedWasm("unexpected, missing or unordered section")
        sections[sid]=Reader(r.take(r.u32()))
    r.done("division module")
    t=sections[1];types=[]
    for _ in range(t.count()):
        if t.byte()!=0x60 or t.count(2)!=2:raise UnsupportedWasm("expected two integer parameters")
        a,b=t.value_type(),t.value_type()
        if t.count(1)!=1 or t.value_type()!=a or a!=b:raise UnsupportedWasm("expected equal parameter/result integer width")
        types.append(a)
    t.done("type section");f=sections[3];ids=[f.u32() for _ in range(f.count())];f.done("function section")
    if not ids or any(i>=len(types) for i in ids):raise UnsupportedWasm("invalid or absent function type")
    ex=sections[7];names={};seen=set()
    if ex.count()!=len(ids):raise UnsupportedWasm("every function must be exported once")
    for _ in ids:
        name=ex.name()
        if ex.byte()!=0:raise UnsupportedWasm("nonfunction export")
        i=ex.u32()
        if i>=len(ids) or i in names or name in seen:raise UnsupportedWasm("invalid or duplicate export/index")
        names[i]=name;seen.add(name)
    ex.done("export section");c=sections[10]
    if c.count()!=len(ids):raise UnsupportedWasm("function/code mismatch")
    rows=[]
    for i,ty in enumerate(ids):
        raw=c.take(c.u32());body=Reader(raw)
        if body.u32()!=0 or body.byte()!=0x20 or body.u32()!=0 or body.byte()!=0x20 or body.u32()!=1:
            raise UnsupportedWasm("expected no locals and ordered local.get 0/1")
        op=body.byte()
        if op not in OPCODES:raise UnsupportedWasm(f"unsupported division opcode 0x{op:02x}")
        bits,name=OPCODES[op]
        if types[ty]!=bits:raise UnsupportedWasm("division opcode/type mismatch")
        if body.byte()!=0x0b:raise UnsupportedWasm("extra instruction or missing End")
        body.done("division body");rows.append(ScalarFunction(i,names[i],name,op,bits,bits,2,sha(raw)))
    c.done("code section");return rows
