"""Synthetic ELF controls only, not musl execution."""
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest
spec=importlib.util.spec_from_file_location("musl",Path(__file__).with_name("linux-musl-check.py"))
musl=importlib.util.module_from_spec(spec)
spec.loader.exec_module(musl)

class Gate(unittest.TestCase):
    def test_elf(self):
        with tempfile.TemporaryDirectory() as dir:
            p=Path(dir)/"tiny"
            h=bytearray(256)
            h[:7]=b"\x7fELF\x02\x01\x01"
            struct.pack_into("<HHI",h,16,3,62,1);struct.pack_into("<Q",h,32,64)
            struct.pack_into("<HHH",h,52,64,56,2)
            struct.pack_into("<IIQQQQQQ",h,64,1,5,0,0,0,256,256,4096)
            struct.pack_into("<IIQQQQQQ",h,120,2,4,192,0,0,32,32,8)
            struct.pack_into("<qQ",h,192,7,1);struct.pack_into("<qQ",h,208,0,0)
            p.write_bytes(h);self.assertTrue(musl.elf_static(p)["no_dt_needed"])
            for offset,fmt,value in [(18,"<H",183),(64,"<I",3),(68,"<I",4),(120,"<I",3),
                (192,"<q",1),(208,"<q",7),(152,"<Q",256),(32,"<Q",0)]:
                bad=bytearray(h);struct.pack_into(fmt,bad,offset,value);p.write_bytes(bad)
                with self.subTest(offset=offset,mutation=value):
                    with self.assertRaises(ValueError):musl.elf_static(p)

if __name__=="__main__":unittest.main()
