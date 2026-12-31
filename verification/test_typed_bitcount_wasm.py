#!/usr/bin/env python3
"""Independent binary fixtures and adversarial decoder controls."""
import pathlib,sys,unittest
sys.dont_write_bytecode=True
from typed_bitcount_wasm import decode,UnsupportedWasm
from test_typed_float_wasm import module,body,sec
ROWS=[("HighZeros",0x7e,0x7e,body(0x79)),("LowZeros32",0x7f,0x7f,body(0x68)),
      ("BitPopulation",0x7e,0x7e,body(0x7b)),("Leading32",0x7f,0x7f,body(0x67)),
      ("Population32",0x7f,0x7f,body(0x69)),("Trailing64",0x7e,0x7e,body(0x7a)),
      ("HighZerosAlias",0x7e,0x7e,body(0x79))]
GOOD=module(ROWS)
BAD=module([("Nope",0x7f,0x7f,b"\x00\x20\x00\x67\x01\x0b")])
class DecodeTests(unittest.TestCase):
    def test_all_mixed_reordered_and_alias(self):
        f=decode(GOOD)
        self.assertEqual([r.export for r in f],[row[0] for row in ROWS])
        self.assertEqual([r.canonical_op for r in f],["i64_clz","i32_ctz","i64_popcnt","i32_clz","i32_popcnt","i64_ctz","i64_clz"])
        self.assertEqual(f[0].body_sha256,f[6].body_sha256)
    def test_type_width(self):
        for p,r,op in [(0x7f,0x7e,0x67),(0x7e,0x7e,0x67),(0x7f,0x7f,0x79),(0x7d,0x7d,0x67),(0x7e,0x7f,0x7b),(0x7b,0x7b,0x7a)]:
            with self.subTest(p=p,r=r,op=op),self.assertRaises(UnsupportedWasm):decode(module([("Test",p,r,body(op))]))
    def test_body_extra_unknown_and_wrong_local(self):
        for b in [b"\x01\x20\x00\x67\x0b",b"\x00\x20\x01\x67\x0b",body(0x45),
                  b"\x00\x20\x00\x67",b"\x00\x20\x00\x67\x0b\x01",b"\x00\x20\x80\x00\x67\x0b",b"\x00\x20\x00\x67\x01\x0b"]:
            with self.subTest(body=b),self.assertRaises(UnsupportedWasm):decode(module([("Test",0x7f,0x7f,b)]))
    def test_structure(self):
        for b in [GOOD[:-1],GOOD+b"\x00",b"\x00asm\x02\x00\x00\x00"+GOOD[8:],module([]),
                  module([ROWS[0],ROWS[0]]),module([("bad-name",0x7f,0x7f,body(0x67))]),BAD,GOOD+sec(0,b"")]:
            with self.subTest(body=b),self.assertRaises(UnsupportedWasm):decode(b)
if __name__=="__main__":
    if len(sys.argv)==3 and sys.argv[1]=="--write-fixture":
        p=pathlib.Path(sys.argv[2]);p.mkdir(parents=True,exist_ok=False);(p/"bitcounts.wasm").write_bytes(GOOD);(p/"unsupported.wasm").write_bytes(BAD)
    else:unittest.main()
