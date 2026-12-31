#!/usr/bin/env python3
"""Independent decoder for a bounded structured i32 branch/countdown CFG cut.

This is deliberately not a general CFG validator: only exact admitted
instruction sequences are accepted, with explicit labels/local types.
"""
from __future__ import annotations
from dataclasses import asdict,dataclass
from typed_scalar_wasm import Reader,UnsupportedWasm,MAX_MODULE_BYTES,MAGIC,sha

def canonical_sleb32(r):
    value=0;encoded=[]
    for i in range(5):
        b=r.byte();encoded.append(b);value|=(b&0x7f)<<(7*i)
        if not b&0x80:
            if b&0x40:value-=1<<(7*(i+1))
            if not -(1<<31)<=value<1<<31:raise UnsupportedWasm("SLEB32 overflow")
            # Conservative canonical subset; padded encodings are valid
            # in some Wasm binaries, but deliberately unsupported here.
            x=value;canonical=[]
            while True:
                n=x&0x7f;x>>=7
                end=(x==0 and n&0x40==0) or (x==-1 and n&0x40!=0)
                canonical.append(n if end else n|0x80)
                if end:break
            if encoded!=canonical:raise UnsupportedWasm("noncanonical SLEB32")
            return value&0xffffffff
    raise UnsupportedWasm("unterminated SLEB32")

def expect(r,b,reason="unsupported structured control instruction sequence"):
    if r.take(len(b))!=b:raise UnsupportedWasm(reason)

@dataclass(frozen=True)
class ControlFunction:
    index:int
    export:str
    kind:str
    arity:int
    slots:int
    body_sha256:str
    taken:int|None=None
    not_taken:int|None=None
    def record(self):return asdict(self)

def decode(data:bytes)->list[ControlFunction]:
    if len(data)>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large for control proof cut")
    r=Reader(data);expect(r,MAGIC,"unknown magic/module version")
    sec={}
    for section_id in (1,3,7,10):
        if r.byte()!=section_id:raise UnsupportedWasm("unexpected, missing or unordered section")
        sec[section_id]=Reader(r.take(r.u32()))
    r.done("module")
    ty=sec[1];type_count=ty.count()
    for _ in range(type_count):
        expect(ty,b"\x60","non-function type")
        if ty.u32()!=1 or ty.value_type()!=32 or ty.u32()!=1 or ty.value_type()!=32:
            raise UnsupportedWasm("control proof requires i32 parameter and result")
    ty.done("type section")
    f=sec[3];types=[f.u32() for _ in range(f.count())];f.done("function section")
    if not types or any(i>=type_count for i in types):raise UnsupportedWasm("invalid function type index")
    ex=sec[7];names={};seen=set()
    if ex.count()!=len(types):raise UnsupportedWasm("every control function must be exported once")
    for _ in types:
        name=ex.name();expect(ex,b"\x00","non-function export");index=ex.u32()
        if name in seen or index in names or index>=len(types):raise UnsupportedWasm("duplicate or invalid function export")
        names[index]=name;seen.add(name)
    ex.done("export section")
    co=sec[10];rows=[]
    if co.count()!=len(types):raise UnsupportedWasm("function/code count mismatch")
    for i in range(len(types)):
        raw=co.take(co.u32());body=Reader(raw);locals_count=body.u32()
        if locals_count==0:
            # block(result i32), i32.const T, local.get 0, br_if 0,
            # drop, i32.const F, end block, end function.
            expect(body,b"\x02\x7f\x41");taken=canonical_sleb32(body)
            expect(body,b"\x20\x00\x0d\x00\x1a\x41");not_taken=canonical_sleb32(body)
            expect(body,b"\x0b\x0b");body.done("branch body")
            rows.append(ControlFunction(i,names[i],"branch",1,3,sha(raw),taken,not_taken))
        elif locals_count==1:
            # Exact finite natural-countdown program. One i32 local
            # initializes to zero, then nested block/loop decrements
            # argument and increments count; condition exits outer block.
            if body.u32()!=1 or body.value_type()!=32:raise UnsupportedWasm("countdown requires exactly one i32 local")
            expect(body,bytes.fromhex("41002101024003402000450d01200141016a2101200041016b21000c000b0b20010b"),
                   "countdown instructions or control depth differ")
            body.done("countdown body")
            rows.append(ControlFunction(i,names[i],"countdown",1,4,sha(raw)))
        else:raise UnsupportedWasm("extra local declaration groups")
    co.done("code section")
    return rows
