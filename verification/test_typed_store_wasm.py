#!/usr/bin/env python3
"""Explicit byte fixtures for stateful source decoding and rejected shapes."""
import unittest
from typed_scalar_wasm import UnsupportedWasm
from typed_store_wasm import decode
from test_typed_scalar_wasm import module,section

MEM=bytes.fromhex("002000200136020020002802000b")
GLOBAL=bytes.fromhex("002000240023000b")
def stateful(memory=True,body=None,state=None):
    if memory:
        params=[0x7f,0x7f];decl=state if state is not None else bytes.fromhex("01010203")
        op=body if body is not None else MEM;sid=5
    else:
        params=[0x7f];decl=state if state is not None else bytes.fromhex("017f01416f0b")
        op=body if body is not None else GLOBAL;sid=6
    # Build the type/function/export/code fields explicitly rather than
    # invoking the compiler. Insert the resource before export section.
    data=module([(params,[0x7f])],[0,0],[(b"Second",0,1),(b"First",0,0)],[op,op])
    index=8+len(section(1,bytes([1,0x60,len(params),*params,1,0x7f])))+len(section(3,bytes([2,0,0])))
    return data[:index]+section(sid,decl)+data[index:]

class StoreDecodeGate(unittest.TestCase):
    def test_arbitrary_named_memory_resource_limits_and_duplicate_functions(self):
        x=decode(stateful())
        self.assertEqual((x.kind,x.memory_min,x.memory_max),("memory_roundtrip",2,3))
        self.assertEqual([(f.export,f.arity,f.slots) for f in x.functions],[("First",2,4),("Second",2,4)])
        self.assertEqual(x.functions[0].body_sha256,x.functions[1].body_sha256)
        self.assertIsNone(decode(stateful(state=bytes.fromhex("010002"))).memory_max)
    def test_named_mutable_global_negative_initializer(self):
        x=decode(stateful(False));self.assertEqual((x.kind,x.global_initial_i32),("global_roundtrip",0xffffffef))
        self.assertEqual([(f.export,f.arity,f.slots) for f in x.functions],[("First",1,2),("Second",1,2)])
    def test_memory_fail_closed(self):
        for state in [b"\x02\0\x01\0\x01",b"\x01\x03\x01",b"\x01\x04\x01",
                      b"\x01\x01\x03\x02",bytes.fromhex("0100818004")]:
            with self.subTest(state=state.hex()),self.assertRaises(UnsupportedWasm):decode(stateful(state=state))
        for body in [MEM.replace(b"\x36\x02\x00",b"\x36\x02\x01"),
                     MEM.replace(b"\x28\x02\x00",b"\x28\x01\x00"),MEM+b"\x0b",
                     MEM.replace(b"\x20\x01",b"\x20\x00",1),MEM[:-1]]:
            with self.subTest(body=body.hex()),self.assertRaises(UnsupportedWasm):decode(stateful(body=body))
    def test_global_fail_closed(self):
        for state in [bytes.fromhex("017f0041030b"),bytes.fromhex("017e0142030b"),bytes.fromhex("017f014183000b"),
                      bytes.fromhex("017f0123000b"),bytes.fromhex("017f014103")]:
            with self.subTest(state=state.hex()),self.assertRaises(UnsupportedWasm):decode(stateful(False,state=state))
        for body in [GLOBAL.replace(b"\x24\x00",b"\x24\x01"),GLOBAL.replace(b"\x23\x00",b"\x23\x01"),
                     GLOBAL+b"\x0b",GLOBAL.replace(b"\x20\x00",b"\x20\x01"),GLOBAL[:-1]]:
            with self.subTest(body=body.hex()),self.assertRaises(UnsupportedWasm):decode(stateful(False,body=body))
if __name__=="__main__":unittest.main()
