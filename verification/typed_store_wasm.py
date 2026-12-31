#!/usr/bin/env python3
"""Independent binary decoder for two conservative stateful Wasm proof cuts.

Admitted modules contain exclusively one memory32 declaration or one
mutable i32 global, and direct exported roundtrip functions of the
corresponding kind. Module initialization and native linking are
explicitly outside the per-dispatch proof.
"""
from __future__ import annotations
from dataclasses import asdict,dataclass
from typed_scalar_wasm import Reader,UnsupportedWasm,MAX_MODULE_BYTES,MAGIC,sha
from typed_control_wasm import canonical_sleb32,expect

@dataclass(frozen=True)
class StoreFunction:
    index:int
    export:str
    kind:str
    arity:int
    slots:int
    body_sha256:str
    def record(self):return asdict(self)

@dataclass(frozen=True)
class StoreModule:
    kind:str
    memory_min:int|None
    memory_max:int|None
    global_initial_i32:int|None
    functions:tuple[StoreFunction,...]
    def record(self):return {**asdict(self),"functions":[f.record() for f in self.functions]}

def decode(data:bytes)->StoreModule:
    if len(data)>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large for stateful proof cut")
    r=Reader(data);expect(r,MAGIC,"unknown magic/module version")
    sec={}
    for section_id in (1,3):
        if r.byte()!=section_id:raise UnsupportedWasm("unexpected type/function section")
        sec[section_id]=Reader(r.take(r.u32()))
    state_id=r.byte()
    if state_id not in (5,6):raise UnsupportedWasm("expected one memory or mutable global section")
    state=Reader(r.take(r.u32()))
    for section_id in (7,10):
        if r.byte()!=section_id:raise UnsupportedWasm("unexpected export/code section")
        sec[section_id]=Reader(r.take(r.u32()))
    r.done("module")
    if state.u32()!=1:raise UnsupportedWasm("exactly one state resource required")
    minimum=maximum=initial=None
    if state_id==5:
        kind="memory_roundtrip";arity=2;slots=4
        flags=state.u32()
        if flags not in (0,1):raise UnsupportedWasm("only nonshared memory32 with optional finite max")
        minimum=state.u32()
        if flags==1:maximum=state.u32()
        if minimum>65536 or (maximum is not None and not minimum<=maximum<=65536):
            raise UnsupportedWasm("memory32 limits outside proof domain")
        body_bytes=bytes.fromhex("2000200136020020002802000b")
    else:
        kind="global_roundtrip";arity=1;slots=2
        if state.value_type()!=32 or state.byte()!=1:raise UnsupportedWasm("expected mutable i32 global")
        expect(state,b"\x41","global initializer must be i32.const")
        initial=canonical_sleb32(state);expect(state,b"\x0b")
        body_bytes=bytes.fromhex("2000240023000b")
    state.done("state section")
    ty=sec[1];types=ty.count()
    for _ in range(types):
        expect(ty,b"\x60","non-function type")
        if ty.u32()!=arity or any(ty.value_type()!=32 for _ in range(arity)) or ty.u32()!=1 or ty.value_type()!=32:
            raise UnsupportedWasm("wrong typed roundtrip signature")
    ty.done("type section")
    f=sec[3];indices=[f.u32() for _ in range(f.count())];f.done("function section")
    if not indices or any(i>=types for i in indices):raise UnsupportedWasm("invalid function type index")
    ex=sec[7];names={};seen=set()
    if ex.count()!=len(indices):raise UnsupportedWasm("one-to-one function exports required")
    for _ in indices:
        name=ex.name();expect(ex,b"\0","only function exports")
        index=ex.u32()
        if index in names or index>=len(indices) or name in seen:raise UnsupportedWasm("duplicate or invalid export")
        names[index]=name;seen.add(name)
    ex.done("export section");code=sec[10]
    if code.count()!=len(indices):raise UnsupportedWasm("function/code count mismatch")
    rows=[]
    for i in range(len(indices)):
        raw=code.take(code.u32());body=Reader(raw)
        if body.u32()!=0:raise UnsupportedWasm("extra locals not supported")
        expect(body,body_bytes,"noncanonical or unsupported state roundtrip opcode/offset/index")
        body.done("roundtrip body")
        rows.append(StoreFunction(i,names[i],kind,arity,slots,sha(raw)))
    code.done("code section")
    return StoreModule(kind,minimum,maximum,initial,tuple(rows))
