#!/usr/bin/env python3
"""Decoder controls and deterministic independent mixed-type binary fixture."""
import pathlib,sys,unittest
sys.dont_write_bytecode=True
from typed_float_wasm import decode,OPCODES,UnsupportedWasm

def u32(value):
    b=[]
    while value>=128:b.append((value&127)|128);value>>=7
    return bytes(b+[value])
def vec(rows):return u32(len(rows))+b"".join(rows)
def sec(n,data):return bytes([n])+u32(len(data))+data
def module(rows):
    # name, parameter type byte, result type byte, raw function body
    ty=vec([b"\x60\x01"+bytes([param])+b"\x01"+bytes([result]) for name,param,result,body in rows])
    funcs=vec([u32(i) for i in range(len(rows))])
    exports=vec([u32(len(name))+name.encode("ascii")+b"\x00"+u32(i) for i,(name,param,result,body) in enumerate(rows)])
    code=vec([u32(len(b))+b for name,p,r,b in rows])
    return b"\x00asm\x01\x00\x00\x00"+sec(1,ty)+sec(3,funcs)+sec(7,exports)+sec(10,code)
def body(op):return bytes([0,0x20,0,op,0x0b])
ROWS=[("ReadPayload",0x7d,0x7f,body(0xbc)),("RebuildFloat",0x7f,0x7d,body(0xbe)),
      ("ReadDouble",0x7c,0x7e,body(0xbd)),("RebuildDouble",0x7e,0x7c,body(0xbf)),
      ("PayloadAlias",0x7d,0x7f,body(0xbc))]
GOOD=module(ROWS)
BAD=module([("Nope",0x7d,0x7f,b"\x00\x20\x00\xbc\x01\x0b")])
class DecodeTests(unittest.TestCase):
    def test_mixed(self):
        functions=decode(GOOD)
        self.assertEqual([f.export for f in functions],[x[0] for x in ROWS])
        self.assertEqual([f.canonical_op for f in functions],["f32_to_i32","i32_to_f32","f64_to_i64","i64_to_f64","f32_to_i32"])
        self.assertEqual(functions[0].body_sha256,functions[4].body_sha256)
    def test_types(self):
        for p,r,op in [(0x7f,0x7f,0xbc),(0x7c,0x7f,0xbc),(0x7f,0x7c,0xbe),
            (0x7d,0x7e,0xbd),(0x7d,0x7d,0xbf),(0x7b,0x7f,0xbc)]:
            with self.subTest(p=p,r=r,op=op),self.assertRaises(UnsupportedWasm):decode(module([("Test",p,r,body(op))]))
    def test_body(self):
        for b in [b"\x01\x20\x00\xbc\x0b",b"\x00\x20\x01\xbc\x0b",body(0x45),
                  b"\x00\x20\x00\xbc",b"\x00\x20\x00\xbc\x0b\x01",b"\x00\x20\x80\x00\xbc\x0b",BAD]:
            with self.subTest(body=b),self.assertRaises(UnsupportedWasm):decode(module([("Test",0x7d,0x7f,b)]))
    def test_structure(self):
        for b in [GOOD[:-1],GOOD+b"\x00",b"\x00asm\x02\x00\x00\x00"+GOOD[8:],module([]),
                  module([ROWS[0],ROWS[0]]),module([("bad-name",0x7d,0x7f,body(0xbc))]),BAD]:
            with self.subTest(body=b),self.assertRaises(UnsupportedWasm):decode(b)
if __name__=="__main__":
    if len(sys.argv)==3 and sys.argv[1]=="--write-fixture":
        p=pathlib.Path(sys.argv[2]);p.mkdir(parents=True,exist_ok=False);(p/"reinterpret.wasm").write_bytes(GOOD);(p/"unsupported.wasm").write_bytes(BAD)
    else:unittest.main()
