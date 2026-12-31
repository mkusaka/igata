#!/usr/bin/env python3
"""Compare actual emitted dispatcher assembly under identical Rust codegen flags."""
from __future__ import annotations
import argparse,difflib,hashlib,json
from pathlib import Path
import re,subprocess

def sha(data):return hashlib.sha256(data).hexdigest()
def normalized_labels(body):
    labels={}
    def name(m):
        label=m[0]
        if label not in labels: labels[label]=f".Llocal{len(labels)}"
        return labels[label]
    return re.sub(r"\.LBB\d+_\d+|\.Lfunc_end\d+",name,body)

def function(asm,index):
    name=f"f{index}"
    m=re.search(r"^_[^\n]*igata_guest"+str(len(name))+re.escape(name)+r":\n",asm,re.M)
    if m is None:return None
    end=asm.find("\n\t.size\t",m.start())
    return None if end<0 else asm[m.start():end]

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--before-guest",type=Path,required=True)
    p.add_argument("--after-guest",type=Path,required=True)
    p.add_argument("--output",type=Path,required=True)
    p.add_argument("--exports",nargs="+",required=True)
    a=p.parse_args();out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    flags=["--crate-name","igata_guest","--edition=2024","--crate-type","lib",
        "-C","opt-level=3","-C","codegen-units=1","--emit","asm"]
    data={"toolchain":subprocess.check_output(["rustc","--version"],text=True).strip(),
          "flags":flags,"guests":{},"exports":{}}
    bodies={}
    for label,guest in (("before",a.before_guest),("after",a.after_guest)):
        guest=guest.resolve(strict=True);lib=guest/"src/lib.rs";asm=out/(label+".s")
        subprocess.run(["rustc",*flags,str(lib),"-o",str(asm)],check=True,timeout=120)
        asm_text=asm.read_text();lib_text=lib.read_text()
        data["guests"][label]={"lib_sha256":sha(lib.read_bytes()),
            "manifest_sha256":sha((guest/"Cargo.toml").read_bytes()),
            "runtime_sha256":sha((guest/"src/runtime.rs").read_bytes()),"assembly_sha256":sha(asm.read_bytes())}
        bodies[label]={}
        for name in a.exports:
            matches=re.findall(r'"'+re.escape(name)+r'"=>Some\((\d+)\)',lib_text)
            if len(matches)!=1:raise RuntimeError("cannot find exact exported dispatcher: "+name)
            index=int(matches[0]);body=function(asm_text,index)
            if body is None:raise RuntimeError("cannot find actual assembly dispatcher f"+str(index))
            bodies[label][name]=body
            (out/f"{label}-{name}.s").write_text(body+"\n")
    if data["guests"]["before"]["manifest_sha256"]!=data["guests"]["after"]["manifest_sha256"]:
        raise RuntimeError("ordinary manifests differ")
    for name in a.exports:
        before,after=bodies["before"][name],bodies["after"][name]
        nb,na=normalized_labels(before),normalized_labels(after)
        delta="\n".join(difflib.unified_diff(nb.splitlines(),na.splitlines(),fromfile="before",tofile="after"))
        (out/f"{name}.diff").write_text(delta+"\n")
        data["exports"][name]={"before_body_sha256":sha(before.encode()),
            "after_body_sha256":sha(after.encode()),"raw_byte_identical":before==after,
            "local_labels_normalized_byte_identical":nb==na,
            "before_lines":len(before.splitlines()),"after_lines":len(after.splitlines()),
            "normalized_diff_sha256":sha(delta.encode())}
    (out/"evidence.json").write_text(json.dumps(data,indent=2)+"\n")
    print(json.dumps(data,indent=2))
if __name__=="__main__": main()
