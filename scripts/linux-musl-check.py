"""Native x86_64 musl executable checks, separate from cross-compilation."""
from __future__ import annotations
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import tarfile

spec=importlib.util.spec_from_file_location("native_checks",Path(__file__).with_name("windows-native-check.py"))
native=importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)
ROOT=Path(__file__).resolve().parents[1]
TARGET="x86_64-unknown-linux-musl"


def elf_static(path: Path) -> dict:
    length=path.stat().st_size
    with path.open("rb") as f:
        h=f.read(64)
        if len(h)!=64 or h[:7]!=b"\x7fELF\x02\x01\x01":
            raise ValueError("not ELF64 little-endian")
        etype,machine,version=struct.unpack_from("<HHI",h,16)
        phoff=struct.unpack_from("<Q",h,32)[0]
        ehsize,entsize,num=struct.unpack_from("<HHH",h,52)
        if (etype not in (2,3) or machine!=62 or version!=1 or ehsize!=64 or entsize!=56
                or not 1<=num<=4096 or not 64<=phoff<=length-entsize*num):
            raise ValueError("wrong native executable architecture/header bounds")
        f.seek(phoff);headers=f.read(entsize*num)
        executable_load=False
        dynamic_count=0
        for offset in range(0,len(headers),entsize):
            ptype,flags,pos,_,_,size,_,_=struct.unpack_from("<IIQQQQQQ",headers,offset)
            if size and (pos>length or size>length-pos):
                raise ValueError("program segment outside ELF file")
            if ptype==3:
                raise ValueError("dynamic ELF interpreter present")
            if ptype==1 and flags&1:
                executable_load=True
            if ptype==2:
                dynamic_count+=1
                if not size or size%16 or size>1024*1024:
                    raise ValueError("invalid dynamic segment")
                f.seek(pos);dyn=f.read(size)
                terminated=False
                for i in range(0,size,16):
                    tag,_=struct.unpack_from("<qQ",dyn,i)
                    if tag==0:
                        terminated=True;break
                    if tag==1:
                        raise ValueError("DT_NEEDED shared library present")
                if not terminated:
                    raise ValueError("unterminated dynamic segment")
        if not executable_load or dynamic_count>1:
            raise ValueError("missing executable load or invalid dynamic inventory")
    return {"machine":machine,"elf_class":64,"type":etype,"program_headers":num,
            "no_pt_interp":True,"no_dt_needed":True}


def artifacts(log: str, root: Path):
    found={};compiler=None;finished=[]
    for line in log.splitlines():
        event=json.loads(line)
        if event.get("reason")=="build-finished":finished.append(event.get("success"))
        if event.get("reason")!="compiler-artifact" or not event.get("executable"):continue
        kind,name=event["target"]["kind"],event["target"]["name"]
        if name not in native.TEST_TARGETS:continue
        path=Path(event["executable"]).resolve(strict=True)
        if not path.is_relative_to(root.resolve()) or event.get("fresh") is not False:
            raise ValueError("wrong target or non-fresh actual artifact")
        elf_static(path)
        if event["profile"]["test"]:
            if name in found or not ("lib" in kind or "test" in kind):
                raise ValueError("unexpected/duplicate test executable")
            found[name]=path
        elif name=="igata" and kind==["bin"]:
            if compiler is not None:raise ValueError("duplicate compiler artifact")
            compiler=path
    if set(found)!=native.TEST_TARGETS or compiler is None or finished!=[True]:
        raise ValueError("incomplete actual native Cargo artifact inventory")
    return found,compiler


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--node",type=Path,required=True)
    p.add_argument("--output",type=Path,required=True)
    args=p.parse_args();out=args.output.resolve()
    out.mkdir(parents=True,exist_ok=False)
    logs={};evidence={"status":"unverified","target":TARGET,"test_cases":{},"logs":logs}
    def run(label,cmd,timeout=1200):
        result=subprocess.run([str(x) for x in cmd],cwd=ROOT,capture_output=True,timeout=timeout)
        a=out/(label+".stdout.log");b=out/(label+".stderr.log")
        a.write_bytes(result.stdout);b.write_bytes(result.stderr)
        logs[label]={"exit":result.returncode,"stdout_sha256":native.sha(a),"stderr_sha256":native.sha(b)}
        if result.returncode:
            print(f"{label}: exit {result.returncode}",flush=True)
            print(result.stderr.decode("utf-8","replace")[-3000:],flush=True)
            raise RuntimeError(label+" failed")
        return result.stdout.decode("utf-8","strict")
    try:
        if platform.system()!="Linux" or platform.machine()!="x86_64" or os.environ.get("RUNNER_ARCH")!="X64":
            raise ValueError("not native Linux x86_64")
        if (os.environ.get("CARGO_NET_OFFLINE")!="true" or os.environ.get("RUSTUP_TOOLCHAIN")!="1.101.0"
                or os.environ.get("CARGO_BUILD_TARGET")!=TARGET or os.environ.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER")!="musl-gcc"):
            raise ValueError("missing fixed offline musl build environment")
        rust=run("rustc",["rustc","-Vv"]);cargo=run("cargo",["cargo","-V"])
        cfg=run("rust-config",["rustc","--print","cfg","--target",TARGET])
        if ("host: x86_64-unknown-linux-gnu\n" not in rust or f"commit-hash: {native.RUST_COMMIT}\n" not in rust
                or "release: 1.101.0\n" not in rust or 'target_arch="x86_64"\n' not in cfg
                or 'target_env="musl"\n' not in cfg or not cargo.startswith("cargo 1.101.0 ")):
            raise ValueError("wrong pinned native host/musl target toolchain")
        run("musl-packages",["dpkg-query","-W","-f=${Package} ${Version} ${Architecture}\\n","musl","musl-dev","musl-tools"])
        run("musl-sources",["apt-cache","policy","musl","musl-dev","musl-tools"])
        run("musl-linker",["musl-gcc","--version"])
        node=args.node.resolve(strict=True)
        archive=node.parent/"node.tar.xz"
        archive_sha=native.sha(archive)
        if archive_sha!="cdeb8670a0c81f51b4dc4ac61919f9b1ad917b304bf8221eb939570663d240f8":
            raise ValueError("official Node archive digest differs")
        with tarfile.open(archive,"r:xz") as tar:
            member=tar.getmember("node-v22.23.5-linux-x64/bin/node")
            if not member.isfile() or member.size!=node.stat().st_size:
                raise ValueError("Node archive binary identity differs")
            selected=tar.extractfile(member)
            if selected is None or hashlib.file_digest(selected,"sha256").hexdigest()!=native.sha(node):
                raise ValueError("Node extracted binary digest differs")
        if Path(shutil.which("node") or "").resolve()!=node:
            raise ValueError("Node subprocess path differs from pinned binary")
        node_id=run("node",[node,"-p","process.version+' '+process.platform+' '+process.arch"]).strip()
        if node_id!="v22.23.5 linux x64":raise ValueError("Node reference identity differs")
        evidence.update(rustc=rust,cargo=cargo.strip(),node=node_id,node_sha256=native.sha(node),node_archive_sha256=archive_sha,
                        node_role="host V8 reference, not musl guest evidence")
        build=out/"build"
        flags=["cargo","test","--locked","--offline","--features","native-simd","--lib"]
        for name in native.CASE_FILES:flags+=["--test",name]
        flags+=["--target",TARGET,"--target-dir",build,"--no-run","--message-format=json"]
        tests,compiler=artifacts(run("build",flags),build)
        evidence["compiler"]={"sha256":native.sha(compiler),"elf":elf_static(compiler)}
        for name in sorted(tests):
            executable=tests[name];digest=native.sha(executable)
            cases=native.inventory(run(name+"-list",[executable,"--list"]),run(name+"-run",[executable,"--test-threads=1"]))
            if name in native.CASE_FILES:
                expected=re.findall(r"(?m)^#\[test\]\s*\nfn (\w+)\(",(ROOT/"tests"/(name+".rs")).read_text())
                if sorted(expected)!=cases or len(expected)!=native.EXPECTED_CASE_COUNTS[name]:
                    raise ValueError("missing actual existing integration tests")
            if native.sha(executable)!=digest:raise ValueError("test executable changed")
            evidence["test_cases"][name]={"passed":len(cases),"failed":0,"ignored":0,"filtered":0,"names":cases,"sha256":digest,"elf":elf_static(executable)}
            print(f"IGATA_NATIVE_MUSL {name}: {len(cases)} passed, 0 failed, 0 ignored, 0 filtered",flush=True)
        # Inspect and directly execute the actual generated static musl guest,
        # not only the test runner. Use the unchanged original callback fixture.
        guest=out/"guest";wat=ROOT/"tests/guests/table_callbacks.wat";driver=ROOT/"tests/fixtures/table_callbacks.in"
        run("guest-generate",[compiler,"compile",wat,"-o",guest,"--split-crates","3","--forward-invoke","invoke_i","--forward-invoke","invoke_ii"])
        (guest/"src/main.rs").write_bytes(driver.read_bytes())
        manifest=guest/"Cargo.toml"
        run("guest-lock",["cargo","generate-lockfile","--offline","--manifest-path",manifest])
        meta=json.loads(run("guest-metadata",["cargo","metadata","--locked","--offline","--format-version","1","--manifest-path",manifest]))
        names=sorted(x["name"] for x in meta["packages"])
        if names!=["igata-group0","igata-group1","igata-group2","igata-guest","igata-support"] or not all(
                x["source"] is None and Path(x["manifest_path"]).resolve().is_relative_to(guest.resolve()) for x in meta["packages"]):
            raise ValueError("actual generated guest dependency graph differs")
        def tree():return {x.relative_to(guest).as_posix():native.sha(x) for x in sorted(guest.rglob("*")) if x.is_file()}
        before=tree();target=out/"guest-target"
        run("guest-build",["cargo","build","--locked","--offline","--target",TARGET,"--target-dir",target,"--manifest-path",manifest])
        binary=target/TARGET/"debug/igata-guest"
        machine=elf_static(binary);digest=native.sha(binary)
        if run("guest-execute",[binary])!="" or native.sha(binary)!=digest or tree()!=before:
            raise ValueError("actual generated fixture result or identity changed")
        evidence["generated_callback_guest"]={"wat_sha256":native.sha(wat),"driver_sha256":native.sha(driver),
            "packages":names,"generated_tree":before,"binary_sha256":digest,"elf":machine,"actual_exit":0}
        evidence["status"]="verified_native_musl_selected_tests"
        print("IGATA_NATIVE_MUSL actual generated callback guest: exit 0, static ELF, graph five packages",flush=True)
    finally:
        evidence["checkout"]=subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip()
        evidence["cargo_lock_sha256"]=native.sha(ROOT/"Cargo.lock")
        (out/"receipt.json").write_text(json.dumps(evidence,indent=2)+"\n",encoding="utf-8")


if __name__=="__main__":main()
