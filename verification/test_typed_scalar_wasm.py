#!/usr/bin/env python3
"""Independent byte fixtures and fail-closed decoder controls."""
import unittest
from typed_scalar_wasm import decode,UnsupportedWasm

def leb(n):
    o=bytearray()
    while n>=128:o.append((n&127)|128);n>>=7
    o.append(n);return bytes(o)
def section(k,data):return bytes([k])+leb(len(data))+data
def module(types,functions,exports,bodies,extra=b""):
    ty=bytes([len(types)])+b"".join(b"\x60"+bytes([len(p)])+bytes(p)+bytes([len(r)])+bytes(r) for p,r in types)
    f=bytes([len(functions)])+bytes(functions)
    ex=bytes([len(exports)])+b"".join(bytes([len(n)])+n+bytes([kind,index]) for n,kind,index in exports)
    co=bytes([len(bodies)])+b"".join(leb(len(b))+b for b in bodies)
    return b"\0asm\x01\0\0\0"+section(1,ty)+section(3,f)+section(7,ex)+section(10,co)+extra
def sample(**kw):
    args={"types":[([0x7f,0x7f],[0x7f]),([0x7e],[0x7f])],
          "functions":[0,1,0],
          "exports":[(b"Wrapped",0,1),(b"SecondCmp",0,2),(b"Compare",0,0)],
          "bodies":[b"\0\x20\0\x20\1\x48\x0b",b"\0\x20\0\xa7\x0b",b"\0\x20\0\x20\1\x48\x0b"]}
    args.update(kw);return module(**args)
class DecodeGate(unittest.TestCase):
    def test_renamed_reordered_duplicate_opcode(self):
        rows=decode(sample())
        self.assertEqual([(x.index,x.export,x.canonical_op,x.arity) for x in rows],
                         [(0,"Compare","i32_lt_s",2),(1,"Wrapped","i32_wrap_i64",1),(2,"SecondCmp","i32_lt_s",2)])
        self.assertEqual(rows[0].body_sha256,rows[2].body_sha256)
    def test_every_represented_opcode(self):
        # Explicit spec byte ranges, not copied from decoder registry.
        expected=[
          (0x45,32,32,1,"i32_eqz"),(0x50,64,32,1,"i64_eqz"),
          (0xa7,64,32,1,"i32_wrap_i64"),(0xac,32,64,1,"i64_extend_i32_s"),
          (0xad,32,64,1,"i64_extend_i32_u"),(0xc0,32,32,1,"i32_extend8_s"),
          (0xc1,32,32,1,"i32_extend16_s"),(0xc2,64,64,1,"i64_extend8_s"),
          (0xc3,64,64,1,"i64_extend16_s"),(0xc4,64,64,1,"i64_extend32_s"),
        ]
        suffixes="eq ne lt_s lt_u gt_s gt_u le_s le_u ge_s ge_u".split()
        for base,width in [(0x46,32),(0x51,64)]:
            expected.extend((base+i,width,32,2,f"i{width}_{suffix}") for i,suffix in enumerate(suffixes))
        for opcode,width,result,arity,name in expected:
            val=0x7f if width==32 else 0x7e
            out=0x7f if result==32 else 0x7e
            body=b"\0\x20\0"+(b"\x20\1" if arity==2 else b"")+bytes([opcode,0x0b])
            row=decode(module([([val]*arity,[out])],[0],[(b"Export",0,0)],[body]))[0]
            self.assertEqual((row.canonical_op,row.input_bits,row.result_bits,row.arity),(name,width,result,arity))
    def test_reject_unknown_or_extra_instructions(self):
        cases=[
          b"\0\x20\0\x20\1\x6a\x0b", # add outside this proof cut
          b"\0\x20\0\x20\1\x48\x01\x0b", # extra nop
          b"\0\x20\1\x20\0\x48\x0b", # swapped source params
          b"\x01\x01\x7f\x20\0\x20\1\x48\x0b", # extra locals
          b"\0\x20\0\x20\1\x53\x0b", # i64 opcode with i32 type
          b"\0\x20\x80\x00\x20\1\x48\x0b", # padded ULEB
          b"\0\x20\0\x20\1\x48", # End missing
          b"\0\x20\0\x20\1\x48\x0b\x0b", # extra bytes
        ]
        for body in cases:
            with self.subTest(body=body),self.assertRaises(UnsupportedWasm):
                decode(sample(bodies=[body,b"\0\x20\0\xa7\x0b",b"\0\x20\0\x20\1\x48\x0b"]))
    def test_reject_module_shape_types_exports(self):
        cases=[
          sample()[:4]+b"\x02"+sample()[5:],sample()[:-1],
          sample(extra=section(0,b"")), # custom outside named domain
          sample(functions=[0,1,2]),
          sample(types=[([0x7d,0x7f],[0x7f]),([0x7e],[0x7f])]),
          sample(exports=[(b"Wrapped",0,1),(b"Wrapped",0,2),(b"Compare",0,0)]),
          sample(exports=[(b"Wrapped",0,1),(b"Second",0,1),(b"Compare",0,0)]),
          sample(exports=[(b"Wrapped",2,1),(b"Second",0,2),(b"Compare",0,0)]),
          sample(exports=[(b"Wrapped",0,1),(b"Second",0,2),(b"bad-name",0,0)]),
          sample(exports=[(b"Wrapped",0,1),(b"Second",0,2)]),
          sample(bodies=[b"\0\x20\0\x20\1\x48\x0b"]),
        ]
        for raw in cases:
            with self.subTest(raw=raw.hex()),self.assertRaises(UnsupportedWasm):decode(raw)
if __name__=="__main__":unittest.main()
