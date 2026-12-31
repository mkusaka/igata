#!/usr/bin/env python3
import pathlib,unittest
from typed_division_wasm import decode,UnsupportedWasm,OPCODES
HERE=pathlib.Path(__file__).resolve().parent
def leb(n):
    out=bytearray()
    while n>=128:out.append((n&127)|128);n>>=7
    out.append(n);return bytes(out)
def vec(rows):return leb(len(rows))+b"".join(rows)
def section(n,data):return bytes([n])+leb(len(data))+data
def fixture(rows):
    # rows = (name, width, opcode, local.get index sequence)
    types=[bytes([0x60,2,t,t,1,t]) for t in (0x7f,0x7e)]
    bodies=[]
    for _,_,op,args in rows:
        b=b"\0"+b"".join(bytes([0x20,i]) for i in args)+bytes([op,0x0b]);bodies.append(leb(len(b))+b)
    exports=[leb(len(n))+n.encode()+b"\0"+leb(i) for i,(n,*_) in enumerate(rows)]
    return b"\0asm\1\0\0\0"+section(1,vec(types))+section(3,vec([bytes([bits==64]) for _,bits,_,_ in rows]))+section(7,vec(exports))+section(10,vec(bodies))
ROWS=[("NarrowQuot",32,0x6e,(0,1)),("NarrowRem",32,0x70,(0,1)),("SignedNarrow",32,0x6d,(0,1)),("WideQuot",64,0x80,(0,1)),("WideRem",64,0x82,(0,1)),("SignedWide",64,0x7f,(0,1)),("AgainNarrow",32,0x6e,(0,1))]
class TestDivisionDecoder(unittest.TestCase):
    def test_all_six_ops_and_alias(self):
        data=fixture(ROWS);self.assertEqual(data,bytes.fromhex((HERE/"typed_division_demo.wasm.hex").read_text()))
        f=decode(data);self.assertEqual(len(f),7);self.assertEqual([v.canonical_op for v in f[:6]], [OPCODES[r[2]][1] for r in ROWS[:6]])
        self.assertEqual(f[0].body_sha256,f[6].body_sha256)
    def test_unsupported(self):
        for bits,op,slots in [(32,0x6f,(0,1)),(64,0x81,(0,1)),(64,0x6d,(0,1)),(32,0x6d,(1,0)),(32,0x6d,(0,1,1))]:
            with self.subTest(bits=bits,op=op,slots=slots):
                with self.assertRaises(UnsupportedWasm):decode(fixture([("Bad",bits,op,slots)]))
    def test_duplicate_and_truncation(self):
        for data in (fixture([ROWS[0],ROWS[0]]),fixture(ROWS)[:-1],fixture(ROWS)+b"\0"):
            with self.assertRaises(UnsupportedWasm):decode(data)
    def test_unsupported_fixture(self):
        with self.assertRaises(UnsupportedWasm):decode(bytes.fromhex((HERE/"typed_division_unsupported.wasm.hex").read_text()))
if __name__=="__main__":unittest.main()
