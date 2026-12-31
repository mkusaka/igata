#!/usr/bin/env python3
"""Independent fail-closed decoder for one narrow scalar Wasm proof domain.

It accepts only direct exported scalar function definitions with one or two
ordered local.get instructions, exactly one supported integer comparison
or conversion, and End. It is not a general Wasm validator or compiler.
Opcode/type/section encodings are from the official WebAssembly Core
binary specification, not Igata's IR or emitted Rust.
"""
from __future__ import annotations
from dataclasses import asdict,dataclass
import hashlib,re

MAX_MODULE_BYTES=2*1024*1024
MAX_FUNCTIONS=64
MAX_EXPORT_NAME=64
MAGIC=b"\x00asm\x01\x00\x00\x00"
TYPES={0x7f:32,0x7e:64}
# opcode -> (source width, result width, arity, independently named operation)
OPCODES={
    0x45:(32,32,1,"i32_eqz"),
    0x50:(64,32,1,"i64_eqz"),
    0xa7:(64,32,1,"i32_wrap_i64"),
    0xac:(32,64,1,"i64_extend_i32_s"),
    0xad:(32,64,1,"i64_extend_i32_u"),
    0xc0:(32,32,1,"i32_extend8_s"),
    0xc1:(32,32,1,"i32_extend16_s"),
    0xc2:(64,64,1,"i64_extend8_s"),
    0xc3:(64,64,1,"i64_extend16_s"),
    0xc4:(64,64,1,"i64_extend32_s"),
}
for width,base in ((32,0x46),(64,0x51)):
    for i,suffix in enumerate(("eq","ne","lt_s","lt_u","gt_s","gt_u","le_s","le_u","ge_s","ge_u")):
        OPCODES[base+i]=(width,32,2,f"i{width}_{suffix}")

class UnsupportedWasm(ValueError):
    """This decoder's documented proof domain does not include the input."""

def sha(data:bytes)->str:return hashlib.sha256(data).hexdigest()

class Reader:
    def __init__(self,data:bytes):
        self.data=data;self.pos=0
    def remaining(self):return len(self.data)-self.pos
    def take(self,size):
        if not isinstance(size,int) or size<0 or size>self.remaining():
            raise UnsupportedWasm("truncated field or invalid length")
        result=self.data[self.pos:self.pos+size];self.pos+=size;return result
    def byte(self):return self.take(1)[0]
    def u32(self):
        # Conservative canonical ULEB32 subset. WebAssembly permits some
        # padded encodings; report them as unsupported rather than silently
        # accepting a different byte interpretation.
        value=0
        for i in range(5):
            b=self.byte();payload=b&0x7f
            if i==4 and payload>15:raise UnsupportedWasm("ULEB32 overflow")
            value|=payload<<(7*i)
            if b&0x80==0:
                if i and payload==0:raise UnsupportedWasm("noncanonical ULEB32 not in proof domain")
                return value
        raise UnsupportedWasm("unterminated ULEB32")
    def count(self,limit=MAX_FUNCTIONS):
        n=self.u32()
        if n>limit:raise UnsupportedWasm("count exceeds typed scalar proof domain")
        return n
    def done(self,what):
        if self.remaining():raise UnsupportedWasm("unexpected trailing bytes in "+what)
    def value_type(self):
        code=self.byte()
        if code not in TYPES:raise UnsupportedWasm("non-integer value type")
        return TYPES[code]
    def name(self):
        n=self.count(MAX_EXPORT_NAME)
        try:s=self.take(n).decode("ascii")
        except UnicodeDecodeError as exc:raise UnsupportedWasm("non-ASCII export name") from exc
        if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]{0,63}",s):
            raise UnsupportedWasm("export name outside auditable identifier subset")
        return s

@dataclass(frozen=True)
class ScalarFunction:
    index:int
    export:str
    canonical_op:str
    opcode:int
    input_bits:int
    result_bits:int
    arity:int
    body_sha256:str
    def record(self):return asdict(self)

def decode(data:bytes)->list[ScalarFunction]:
    if len(data)>MAX_MODULE_BYTES:raise UnsupportedWasm("module too large for scalar proof cut")
    r=Reader(data)
    if r.take(8)!=MAGIC:raise UnsupportedWasm("unknown magic/module version")
    sections={}
    # No imports, tables, globals, memory, start, data or custom sections.
    # Any extra section must receive a separate independent semantics model.
    for section_id in (1,3,7,10):
        if r.byte()!=section_id:raise UnsupportedWasm("unexpected, missing or unordered section")
        sections[section_id]=Reader(r.take(r.u32()))
    r.done("module")
    ty=sections[1];types=[]
    for _ in range(ty.count()):
        if ty.byte()!=0x60:raise UnsupportedWasm("non-function type")
        params=tuple(ty.value_type() for _ in range(ty.count(2)))
        results=tuple(ty.value_type() for _ in range(ty.count(1)))
        if len(params) not in (1,2) or len(results)!=1:
            raise UnsupportedWasm("unsupported function type arity")
        types.append((params,results))
    ty.done("type section")
    f=sections[3];type_ids=[f.u32() for _ in range(f.count())]
    f.done("function section")
    if not type_ids or any(i>=len(types) for i in type_ids):
        raise UnsupportedWasm("missing functions or invalid type index")
    ex=sections[7];names={};names_seen=set()
    n=ex.count()
    if n!=len(type_ids):raise UnsupportedWasm("every function must have exactly one export")
    for _ in range(n):
        name=ex.name()
        if ex.byte()!=0:raise UnsupportedWasm("non-function export")
        index=ex.u32()
        if index>=len(type_ids) or index in names or name in names_seen:
            raise UnsupportedWasm("duplicate name/index or invalid export index")
        names[index]=name;names_seen.add(name)
    ex.done("export section")
    code=sections[10]
    if code.count()!=len(type_ids):raise UnsupportedWasm("function/code count mismatch")
    functions=[]
    for index,type_index in enumerate(type_ids):
        raw_body=code.take(code.u32());body=Reader(raw_body)
        if body.u32()!=0:raise UnsupportedWasm("extra locals outside scalar proof cut")
        params,results=types[type_index];arity=len(params)
        for i in range(arity):
            if body.byte()!=0x20 or body.u32()!=i:
                raise UnsupportedWasm("expected ordered local.get of original parameters")
        opcode=body.byte()
        if opcode not in OPCODES:raise UnsupportedWasm(f"unsupported integer opcode 0x{opcode:02x}")
        width,result,expected_arity,canonical=OPCODES[opcode]
        if arity!=expected_arity or params!=(width,)*arity or results!=(result,):
            raise UnsupportedWasm("opcode/type signature mismatch")
        if body.byte()!=0x0b:raise UnsupportedWasm("extra instruction or missing End")
        body.done("function body")
        functions.append(ScalarFunction(index,names[index],canonical,opcode,width,result,arity,sha(raw_body)))
    code.done("code section")
    return functions
