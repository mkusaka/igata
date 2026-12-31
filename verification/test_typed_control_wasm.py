#!/usr/bin/env python3
"""Independent binary control fixtures, canonical integer and CFG rejections."""
import unittest
from typed_scalar_wasm import UnsupportedWasm,Reader
from typed_control_wasm import decode,canonical_sleb32
from test_typed_scalar_wasm import module

# Explicit source byte fixtures: valid branch of 41/7 and exact countdown.
BRANCH=bytes.fromhex("00027f412920000d001a41070b0b")
COUNTDOWN=bytes.fromhex("01017f41002101024003402000450d01200141016a2101200041016b21000c000b0b20010b")
def fixture(branch=BRANCH,loop=COUNTDOWN):
    return module([([0x7f],[0x7f])],[0,0],[(b"RepeatUntilZero",0,1),(b"Pick",0,0)],[branch,loop])

class ControlDecodeGate(unittest.TestCase):
    def test_both_shapes_named_and_reordered(self):
        rows=decode(fixture())
        self.assertEqual([(r.index,r.export,r.kind,r.slots) for r in rows],
            [(0,"Pick","branch",3),(1,"RepeatUntilZero","countdown",4)])
        self.assertEqual((rows[0].taken,rows[0].not_taken),(41,7))
    def test_branch_negative_i32_constants_and_canonical_sleb(self):
        r=decode(fixture(bytes.fromhex("00027f417f20000d001a4180808080780b0b")))[0]
        self.assertEqual((r.taken,r.not_taken),(0xffffffff,0x80000000))
        for raw,want in [(bytes.fromhex("7f"),0xffffffff),(bytes.fromhex("ffffffff07"),0x7fffffff),(b"\0",0)]:
            self.assertEqual(canonical_sleb32(Reader(raw)),want)
        for raw in [bytes.fromhex("8000"),bytes.fromhex("8080808010"),bytes.fromhex("8080808080"),bytes.fromhex("ffffffff0f")]:
            with self.subTest(raw=raw.hex()),self.assertRaises(UnsupportedWasm):canonical_sleb32(Reader(raw))
    def test_control_fail_closed(self):
        for b in [
            BRANCH.replace(b"\x0d\x00",b"\x0d\x01"),
            BRANCH.replace(b"\x20\x00",b"\x20\x01"),
            BRANCH.replace(b"\x1a\x41",b"\x01\x1a\x41"),
            BRANCH[:-1],BRANCH+b"\x01",
        ]:
            with self.subTest(b=b.hex()),self.assertRaises(UnsupportedWasm):decode(fixture(branch=b))
        for b in [
            COUNTDOWN.replace(b"\x0d\x01",b"\x0d\x00"),
            COUNTDOWN.replace(b"\x6b",b"\x6a"),
            COUNTDOWN.replace(b"\x0c\x00",b"\x0c\x01"),
            COUNTDOWN.replace(b"\x01\x01\x7f",b"\x01\x01\x7e",1),
            COUNTDOWN.replace(b"\x41\x01\x6a",b"\x41\x02\x6a"),
            COUNTDOWN+b"\x0b",COUNTDOWN[:-1],
        ]:
            with self.subTest(b=b.hex()),self.assertRaises(UnsupportedWasm):decode(fixture(loop=b))
if __name__=="__main__":unittest.main()
