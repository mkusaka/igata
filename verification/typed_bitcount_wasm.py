#!/usr/bin/env python3
"""Fail-closed independent binary decoder for named unary integer bitcounts."""
from __future__ import annotations
from dataclasses import dataclass,asdict
from typed_scalar_wasm import Reader,UnsupportedWasm,MAX_MODULE_BYTES,MAGIC,sha

# WebAssembly Core binary instruction bytes, independently identified.
OPCODES={0x67:("i32","i32_clz"),0x68:("i32","i32_ctz"),0x69:("i32","i32_popcnt"),
         0x79:("i64","i64_clz"),0x7a:("i64","i64_ctz"),0x7b:("i64","i64_popcnt")}
TYPES={0x7f:"i32",0x7e:"i64"}
@dataclass(frozen=True)
class BitcountFunction:
    index:int
    export:str
    opcode:int
    canonical_op:str
    param_type:str
    result_type:str
    body_sha256:str
    def record(self):return asdict(self)

def ty(r):
    b=r.byte()
    if b not in TYPES:raise UnsupportedWasm("non-integer bitcount type")
    return TYPES[b]

def decode(data:bytes)->list[BitcountFunction]:
    if len(data)>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large for bitcount proof cut")
    r=Reader(data)
    if r.take(8)!=MAGIC:raise UnsupportedWasm("unknown Wasm magic/version")
    sections={}
    for sid in (1,3,7,10):
        if r.byte()!=sid:raise UnsupportedWasm("unexpected, missing or unordered section")
        sections[sid]=Reader(r.take(r.u32()))
    r.done("typed bitcount module")
    t=sections[1];types=[]
    for _ in range(t.count()):
        if t.byte()!=0x60 or t.count(1)!=1:raise UnsupportedWasm("expected unary function type")
        param=ty(t)
        if t.count(1)!=1:raise UnsupportedWasm("expected one result type")
        result=ty(t);types.append((param,result))
    t.done("type section")
    f=sections[3];indices=[f.u32() for _ in range(f.count())];f.done("function section")
    if not indices or any(i>=len(types) for i in indices):raise UnsupportedWasm("invalid or missing function type")
    ex=sections[7];names={};seen=set()
    if ex.count()!=len(indices):raise UnsupportedWasm("every function must be exported exactly once")
    for _ in indices:
        name=ex.name()
        if ex.byte()!=0:raise UnsupportedWasm("non-function export")
        i=ex.u32()
        if i>=len(indices) or i in names or name in seen:raise UnsupportedWasm("invalid or duplicate export/index")
        names[i]=name;seen.add(name)
    ex.done("export section")
    code=sections[10]
    if code.count()!=len(indices):raise UnsupportedWasm("function/code count mismatch")
    functions=[]
    for i,ti in enumerate(indices):
        raw=code.take(code.u32());body=Reader(raw)
        if body.u32()!=0 or body.byte()!=0x20 or body.u32()!=0:raise UnsupportedWasm("expected no locals and local.get 0")
        op=body.byte()
        if op not in OPCODES:raise UnsupportedWasm(f"unsupported bitcount opcode 0x{op:02x}")
        value_type,canonical=OPCODES[op]
        if types[ti]!=(value_type,value_type):raise UnsupportedWasm("bitcount opcode/type mismatch")
        if body.byte()!=0x0b:raise UnsupportedWasm("extra instruction or missing End")
        body.done("function body")
        functions.append(BitcountFunction(i,names[i],op,canonical,value_type,value_type,sha(raw)))
    code.done("code section")
    return functions
