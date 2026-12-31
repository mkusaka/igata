"""Synthetic parser controls only; not native Windows execution."""
import importlib.util
import json
import os
from pathlib import Path
import struct
import tempfile
import unittest

spec=importlib.util.spec_from_file_location("native",Path(__file__).with_name("windows-native-check.py"))
native=importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)

class Gate(unittest.TestCase):
    def test_inventory(self):
        listing="a: test\nb: test\n2 tests, 0 benchmarks\n"
        valid="running 2 tests\ntest a ... ok\ntest b ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
        self.assertEqual(native.inventory(listing,valid),["a","b"])
        for bad in (valid.replace("b ... ok","c ... ok"),valid.replace("0 ignored","1 ignored"),
                    valid.replace("0 filtered","1 filtered"),valid.replace("test a ... ok","test a ... FAILED"),
                    valid+valid,valid.replace("test b ... ok\n","")):
            with self.assertRaises(ValueError):native.inventory(listing,bad)

    def test_machine(self):
        with tempfile.TemporaryDirectory() as directory:
            p=Path(directory)/"x.exe"
            hdr=bytearray(128);hdr[:2]=b"MZ";struct.pack_into("<I",hdr,60,64);hdr[64:68]=b"PE\x00\x00"
            struct.pack_into("<HH",hdr,68,0xaa64,2);struct.pack_into("<H",hdr,86,2)
            p.write_bytes(hdr);self.assertEqual(native.pe_machine(p),0xaa64)
            struct.pack_into("<H",hdr,68,0x8664);p.write_bytes(hdr);self.assertEqual(native.pe_machine(p),0x8664)
            for offset in [0,129]:
                struct.pack_into("<I",hdr,60,offset);p.write_bytes(hdr)
                with self.assertRaises(ValueError):native.pe_machine(p)
            struct.pack_into("<I",hdr,60,64);hdr[64:68]=b"NOPE";p.write_bytes(hdr)
            with self.assertRaises(ValueError):native.pe_machine(p)

    def test_actual_artifact_inventory(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory); hdr=bytearray(128);hdr[:2]=b"MZ";struct.pack_into("<I",hdr,60,64);hdr[64:68]=b"PE\x00\x00"
            struct.pack_into("<HH",hdr,68,0xaa64,1);struct.pack_into("<H",hdr,86,2)
            rows=[]
            for name in sorted(native.TEST_TARGETS)+["compiler"]:
                path=root/(name+".exe");path.write_bytes(hdr)
                rows.append({"reason":"compiler-artifact","executable":str(path),"target":{"name":"igata" if name=="compiler" else name,
                    "kind":["bin"] if name=="compiler" else ["lib" if name=="igata" else "test"]},"profile":{"test":name!="compiler"}})
            def encoded(items):return "\n".join(json.dumps(row) for row in items)
            tests,compiler=native.build_artifacts(encoded(rows),root,0xaa64)
            self.assertEqual(set(tests),native.TEST_TARGETS)
            expected=(root/"compiler.exe").resolve(strict=True)
            self.assertEqual(compiler,expected)
            self.assertTrue(compiler.samefile(root/"compiler.exe"))
            # A lexical alias is not a different executable identity. The
            # real Windows temp directory can use an 8.3 short path.
            alias=root/"alias.exe";os.link(expected,alias)
            self.assertTrue(alias.samefile(compiler))
            unrelated=root/"unrelated.exe";unrelated.write_bytes(hdr)
            self.assertFalse(unrelated.samefile(compiler))
            if os.name != "nt":
                alias_dir=root/"lexical-alias";alias_dir.symlink_to(root,target_is_directory=True)
                self.assertEqual((alias_dir/"compiler.exe").resolve(strict=True),expected)
            for bad in (rows[:-1],rows[1:],rows+[rows[0]]):
                with self.assertRaises(ValueError):native.build_artifacts(encoded(bad),root,0xaa64)
            with self.assertRaises(ValueError):native.build_artifacts(encoded(rows),root,0x8664)
            rows[0]["executable"]=str(root.parent/"absent.exe")
            with self.assertRaises(OSError):native.build_artifacts(encoded(rows),root,0xaa64)

if __name__=="__main__":unittest.main()
