#!/usr/bin/env python3
"""Independent fail-closed decoder for a narrow arbitrary-input float proof cut."""
from __future__ import annotations
from dataclasses import dataclass,asdict
from typed_scalar_wasm import Reader,UnsupportedWasm,MAX_MODULE_BYTES,MAGIC,sha

TYPES={0x7f:"i32",0x7e:"i64",0x7d:"f32",0x7c:"f64"}
OPCODES={
    0xbc:("f32","i32","f32_to_i32"),
    0xbd:("f64","i64","f64_to_i64"),
    0xbe:("i32","f32","i32_to_f32"),
    0xbf:("i64","f64","i64_to_f64"),
}
@dataclass(frozen=True)
class FloatFunction:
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
    if b not in TYPES:raise UnsupportedWasm("unsupported float reinterpret type")
    return TYPES[b]

def decode(data:bytes)->list[FloatFunction]:
    if len(data)>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large for typed float proof cut")
    r=Reader(data)
    if r.take(8)!=MAGIC:raise UnsupportedWasm("unknown Wasm magic/version")
    sections={}
    for sid in (1,3,7,10):
        if r.byte()!=sid:raise UnsupportedWasm("unexpected, missing or unordered section")
        sections[sid]=Reader(r.take(r.u32()))
    r.done("typed float module")
    t=sections[1];types=[]
    for _ in range(t.count()):
        if t.byte()!=0x60 or t.count(1)!=1:raise UnsupportedWasm("expected unary function type")
        param=ty(t)
        if t.count(1)!=1:raise UnsupportedWasm("expected one result type")
        result=ty(t)
        types.append((param,result))
    t.done("type section")
    f=sections[3];indices=[f.u32() for _ in range(f.count())]
    f.done("function section")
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
        if op not in OPCODES:raise UnsupportedWasm(f"unsupported float opcode 0x{op:02x}")
        param,result,canonical=OPCODES[op]
        if types[ti]!=(param,result):raise UnsupportedWasm("reinterpret opcode/type mismatch")
        if body.byte()!=0x0b:raise UnsupportedWasm("extra instruction or missing End")
        body.done("function body")
        functions.append(FloatFunction(i,names[i],op,canonical,param,result,sha(raw)))
    code.done("code section")
    return functions
