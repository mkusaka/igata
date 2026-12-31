#!/usr/bin/env python3
"""Synthetic fail-closed preflight parser/selection/resource tests; no builds."""
import importlib.util,json,os,pathlib,tempfile,unittest
from unittest import mock
spec=importlib.util.spec_from_file_location("shard_preflight",pathlib.Path(__file__).with_name("duckdb-shard-preflight.py"))
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)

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
