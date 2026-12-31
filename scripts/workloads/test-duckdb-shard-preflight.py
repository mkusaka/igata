#!/usr/bin/env python3
"""Synthetic fail-closed preflight parser/selection/resource tests; no builds."""
import importlib.util,json,os,pathlib,struct,tempfile,unittest
from unittest import mock
spec=importlib.util.spec_from_file_location("shard_preflight",pathlib.Path(__file__).with_name("duckdb-shard-preflight.py"))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)

def synthetic_elf(text_name=".text.foo"):
    names=b"\0"+text_name.encode()+b"\0.lrodata unusual\0.bss.x\0.shstrtab\0"
    text_off=64;rodata_off=80;names_off=88;shoff=(names_off+len(names)+7)//8*8
    identifier=b"\x7fELF\x02\x01\x01"+bytes(9)
    header=m.ELF_HEADER.pack(identifier,1,62,1,0,0,shoff,0,64,0,0,64,5,4)
    entries=[(0,0,0,0,0,0,0,0,0,0),(1,1,6,0,text_off,16,0,0,16,0),
             (names.index(b".lrodata"),1,0x10000002,0,rodata_off,8,0,0,8,0),
             (names.index(b".bss.x"),8,3,0,names_off,64,0,0,8,0),
             (names.index(b".shstrtab"),3,0,0,names_off,len(names),0,0,1,0)]
    contents=header+bytes(16)+bytes(8)+names+bytes(shoff-names_off-len(names))
    return contents+b"".join(m.SECTION_HEADER.pack(*row) for row in entries),shoff

MEMBER="igata.long.synthetic.0.rcgu.o"
def ar_member(name,body):
    raw=name.encode().ljust(16)+b"0".ljust(12)+b"0".ljust(6)+b"0".ljust(6)+b"644".ljust(8)+str(len(body)).encode().ljust(10)+b"`\n"
    return raw+body+(b"\n" if len(body)%2 else b"")
def synthetic_archive(elf,offset=0,duplicate=False):
    longnames=(MEMBER+"/\n").encode()
    archive=b"!<arch>\n"+ar_member("//",longnames)+ar_member("lib.rmeta/",b"metadata")+ar_member(f"/{offset}",elf)
    return archive+(ar_member("/0",elf) if duplicate else b"")
def readelf_synthetic(name=MEMBER,text_name=".text.foo"):
    # Unusual section name/format breaks the previous text parser, but is
    # entirely represented by the actual ELF binary section header/string table.
    name_bytes=len(b"\0"+text_name.encode()+b"\0.lrodata unusual\0.bss.x\0.shstrtab\0")
    return f"""File: test.rlib(lib.rmeta)
File: test.rlib({name})
There are 5 section headers, starting at offset 0x0:
 [ 0] NULL 00000000 000000 000000 00 0 0 0
 [ 1] {text_name[:256]} PROGBITS 00000000 000040 000010 00 AX 0 0 16
 [ 2] .lrodata unusual PROGBITS 00000000 000050 000008 00 Al 0 0 8
 [ 3] .bss.x NOBITS 00000000 000058 000040 00 WA 0 0 8
 [ 4] .shstrtab STRTAB 00000000 000058 {name_bytes:06x} 00 0 0 1
"""

class Preflight(unittest.TestCase):
    def test_group_source_inventory_and_duplicates(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp);src=root/"src";src.mkdir()
            for i in range(3):
                (src/f"group{i}").mkdir();(src/f"group{i}/Cargo.toml").write_text("manifest")
                (src/f"group{i}.rs").write_text(f'include!("part{i}.rs");\n')
                (src/f"part{i}.rs").write_text("x"*(i+1))
            a=m.group_inventory(root,count=3);self.assertEqual([x["index"] for x in a],[0,1,2])
            self.assertEqual(a[2]["part_hashes"]["part2.rs"],m.digest(src/"part2.rs"))
            (src/"group2.rs").write_text('include!("part1.rs");\n')
            with self.assertRaises(RuntimeError):m.group_inventory(root,count=3)
            (src/"group2.rs").write_text('include!("part2.rs");\ninclude!("../escape.rs");\n')
            with self.assertRaises(RuntimeError):m.group_inventory(root,count=3)
    def test_representative_selection(self):
        groups=[{"index":i,"included_source_bytes":v} for i,v in [(0,99),(240,101),(4,20),(5,20),(7,19)]]
        self.assertEqual(m.select(groups),[0,240,4])
        with self.assertRaises(RuntimeError):m.select(groups[1:])
    def test_exact_dependency_closure(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp);packages=[];nodes=[]
            names=["igata-guest","igata-support"]+[f"igata-group{i}" for i in range(256)]
            for name in names:
                folder=root/name;folder.mkdir();f=folder/"Cargo.toml";f.write_text("manifest")
                packages.append({"name":name,"id":name,"source":None,"manifest_path":str(f),"targets":[{"kind":["lib"]}]})
                nodes.append({"id":name,"dependencies":["igata-support"] if name.startswith("igata-group") else []})
            meta={"packages":packages,"resolve":{"nodes":nodes}}
            ids=m.closure(meta,root,[0,240,4]);self.assertEqual(set(ids),{"igata-support","igata-group0","igata-group240","igata-group4"})
            row=next(x for x in nodes if x["id"]=="igata-group4");row["dependencies"].append("igata-group9")
            with self.assertRaises(RuntimeError):m.closure(meta,root,[0,240,4])
            row["dependencies"].pop()
            packages[1]["source"]="registry+https://example.invalid"
            with self.assertRaises(RuntimeError):m.closure(meta,root,[0,240,4])
    def test_actual_artifact_profile_gate(self):
        with tempfile.TemporaryDirectory() as tmp:
            t=pathlib.Path(tmp);ids={f"p{i}":f"crate{i}" for i in range(4)}
            rows=[]
            for k,n in ids.items():
                f=t/(n+".rlib");f.write_bytes(b"test")
                rows.append({"reason":"compiler-artifact","package_id":k,"profile":{"opt_level":"s","debuginfo":0,"debug_assertions":True,"overflow_checks":True,"test":False},
                     "target":{"kind":["lib"]},"filenames":[str(f)],"fresh":False,"executable":None})
            raw=t/"msg.jsonl"
            def write(v):raw.write_text("\n".join(json.dumps(x) for x in v)+"\n")
            write(rows);self.assertEqual(len(m.cargo_artifacts(raw,t,ids,"s")),4)
            for key,val in (("fresh",True),("package_id","outside"),("executable","bad"),("profile",{"opt_level":"1","debuginfo":0,"test":False}),("target",{"kind":["test"]})):
                with self.subTest(key=key):
                    bad=[dict(x) for x in rows];bad[0][key]=val;write(bad)
                    with self.assertRaises(RuntimeError):m.cargo_artifacts(raw,t,ids,"s")
            write(rows[:-1])
            with self.assertRaises(RuntimeError):m.cargo_artifacts(raw,t,ids,"s")
            raw.write_text("unparsed data\n")
            with self.assertRaises(RuntimeError):m.cargo_artifacts(raw,t,ids,"s")
    def test_elf_member_and_alloc_aggregation(self):
        sample="""File: g.rlib(lib.rmeta)
 [ 1] .rmeta PROGBITS 00000000 000040 000100 00 E 0 0 1
File: g.rlib(igata.cgu.0.rcgu.o)
 [ 0] NULL 00000000 000000 000000 00 0 0 0
 [ 1] .text.f PROGBITS 00000000 000040 000100 00 AX 0 0 16
 [ 2] .rodata.x PROGBITS 00000000 000140 000020 00 A 0 0 8
 [ 3] .eh_frame PROGBITS 00000000 000160 000018 00 A 0 0 8
 [ 4] .data.x PROGBITS 00000000 000180 000010 00 WA 0 0 4
 [ 5] .bss.x NOBITS 00000000 000190 000040 00 WA 0 0 4
 [ 6] .symtab SYMTAB 00000000 000190 000010 18 0 0 8
File: g.rlib(igata.cgu.1.rcgu.o)
 [ 1] .text.g PROGBITS 00000000 000040 000010 00 AXG 0 0 4
"""
        with tempfile.TemporaryDirectory() as tmp:
            f=pathlib.Path(tmp)/"readelf.log";f.write_text(sample);r=m.parse_sections(f);tot=r["totals"]
            self.assertEqual(r["metadata_members"],1);self.assertEqual(tot["executable_text"],0x110)
            self.assertEqual(tot["rodata"],0x20);self.assertEqual(tot["allocated_readonly"],0x38)
            self.assertEqual(tot["allocated_writable"],0x10);self.assertEqual(tot["allocated_nobits"],0x40)
            self.assertEqual(tot["allocated_filebacked"],0x158)
            # Unrecognized allocated row, unknown object member, and
            # no actual ELF objects must not be accepted.
            for bad in [sample.replace("000100 00 AX","INVALID 00 AX"),sample.replace("igata.cgu.0.rcgu.o","mystery"),
                        sample.split("File: g.rlib(igata.cgu.0.rcgu.o)")[0]]:
                f.write_text(bad)
                with self.assertRaises(RuntimeError):m.parse_sections(f)
    def test_binary_elf_unusual_text_and_exact_crosscheck(self):
        elf,_=synthetic_elf()
        with tempfile.TemporaryDirectory() as tmp:
            path=pathlib.Path(tmp);a=path/"test.rlib";r=path/"readelf.log"
            a.write_bytes(synthetic_archive(elf));r.write_text(readelf_synthetic())
            with self.assertRaisesRegex(RuntimeError,"unparsed ELF section"):
                m.parse_sections(r)
            result=m.parse_archive_sections(a,r);s=result["totals"];cross=result["readelf_crosscheck"]
            self.assertEqual(s["executable_text"],16);self.assertEqual(s["rodata"],8)
            self.assertEqual(s["allocated_filebacked"],24);self.assertEqual(s["allocated_nobits"],64)
            self.assertEqual(cross["unparsed_text_rows"],1);self.assertEqual(cross["checked_text_rows"],3)
            self.assertEqual(cross["binary_section_indexes_crosschecked"],5)
            for bad in (readelf_synthetic().replace("000010 00 AX","000011 00 AX"),
                        readelf_synthetic().replace("[ 3]","[ 2]"),readelf_synthetic().replace("[ 4]","[ 5]"),
                        readelf_synthetic().replace("There are 5","There are 4"),readelf_synthetic("wrong.o"),
                        "\n".join(readelf_synthetic().splitlines()[:-1])+"\n"):
                r.write_text(bad)
                with self.assertRaises(RuntimeError):m.parse_archive_sections(a,r)
    def test_readelf_exact_256_byte_prefix_only(self):
        name=".text."+"x"*315;elf,_=synthetic_elf(name)
        with tempfile.TemporaryDirectory() as tmp:
            path=pathlib.Path(tmp);a=path/"test.rlib";r=path/"readelf.log";a.write_bytes(synthetic_archive(elf))
            good=readelf_synthetic(text_name=name);r.write_text(good)
            result=m.parse_archive_sections(a,r)
            self.assertEqual(result["readelf_crosscheck"]["truncated_text_names"],1)
            for bad in (good.replace(name[:256],name[:255]),good.replace(name[:256],name[:255]+"z")):
                r.write_text(bad)
                with self.assertRaisesRegex(RuntimeError,"readelf section name contradicts"):
                    m.parse_archive_sections(a,r)
    def test_binary_elf_corruption_and_archive_ambiguity(self):
        elf,shoff=synthetic_elf()
        def mutate(off,fmt,value):
            b=bytearray(elf);struct.pack_into(fmt,b,off,value);return bytes(b)
        invalid=[mutate(4,"<B",1),mutate(18,"<H",183),mutate(40,"<Q",2**40),
                 mutate(62,"<H",99),mutate(shoff+64,"<I",2**31),
                 mutate(shoff+64+24,"<Q",len(elf)+1),mutate(shoff+64+32,"<Q",2**40),
                 mutate(shoff+64+48,"<Q",3),mutate(shoff+4*64+4,"<I",1),elf[:-1]]
        with tempfile.TemporaryDirectory() as tmp:
            path=pathlib.Path(tmp);a=path/"test.rlib";r=path/"readelf.log";r.write_text(readelf_synthetic())
            bad=[synthetic_archive(e) for e in invalid]+[synthetic_archive(elf,offset=1),synthetic_archive(elf,duplicate=True),synthetic_archive(elf)[:-1],b"!<thin>\n"]
            for data in bad:
                a.write_bytes(data)
                with self.assertRaises(RuntimeError):m.parse_archive_sections(a,r)
    def test_profile_flags_and_conflict(self):
        with mock.patch.dict(os.environ,{},clear=True):
            env=m.actual_env("s",True)
            self.assertEqual(env["CARGO_PROFILE_DEV_OPT_LEVEL"],"s");self.assertEqual(env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f"),m.FLAGS)
        with mock.patch.dict(os.environ,{"RUSTFLAGS":"bad"},clear=True):
            with self.assertRaises(RuntimeError):m.actual_env("0",True)
    def test_guard_preflight_never_launches(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=pathlib.Path(tmp);fake={"host_kib":{"MemAvailable":1},"events":{"oom":0,"oom_kill":0}}
            with mock.patch.object(m,"memory",return_value=fake),mock.patch.object(m.subprocess,"Popen") as proc:
                with self.assertRaises(RuntimeError):m.guarded(["must-not-run"],p,{},p,"blocked",p)
                proc.assert_not_called()
    def test_live_only_enoent_retry(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=pathlib.Path(tmp)
            with mock.patch.object(m.os,"walk",side_effect=[FileNotFoundError(),FileNotFoundError(),iter([])]) as w:
                self.assertEqual(m.tree_bytes(root,live=True),0);self.assertEqual(w.call_count,3)
            with mock.patch.object(m.os,"walk",side_effect=FileNotFoundError()) as w:
                with self.assertRaises(FileNotFoundError):m.tree_bytes(root,live=False)
                self.assertEqual(w.call_count,1)
            with mock.patch.object(m.os,"walk",side_effect=PermissionError()) as w:
                with self.assertRaises(PermissionError):m.tree_bytes(root,live=True)
                self.assertEqual(w.call_count,1)
if __name__=="__main__":unittest.main()
