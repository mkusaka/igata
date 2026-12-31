#!/usr/bin/env python3
"""Check the same actual memory guest under ordinary Cargo, independently of Verus."""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=Path)
    p.add_argument("--cargo",default="cargo")
    args=p.parse_args()
    output=args.output.resolve()
    proof=json.loads((output/"evidence.json").read_text())
    guest=output/"guest"
    files={"src/part0.rs":"emitted_part_sha256","src/runtime.rs":"native_runtime_sha256",
           "src/lib.rs":"ordinary_library_sha256","Cargo.toml":"ordinary_manifest_sha256"}
    def check():
        if any(digest(guest/f)!=proof[k] for f,k in files.items()):
            raise RuntimeError("ordinary generated source or manifest differs from proof")
    check()
    consumer=output/"ordinary-consumer"
    (consumer/"src").mkdir(parents=True,exist_ok=False)
    (consumer/"Cargo.toml").write_text('[package]\nname = "memory-ordinary-consumer"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\nigata-guest={path="../guest"}\n')
    (consumer/"src/main.rs").write_bytes(Path(__file__).with_name("memory_consumer.rs").read_bytes())
    env=dict(os.environ)
    env.update(CARGO_TARGET_DIR=str(output/"ordinary-target"),CARGO_BUILD_JOBS="1",
        CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    version=subprocess.check_output([args.cargo,"--version"],text=True,env=env).strip()
    subprocess.run([args.cargo,"generate-lockfile","--offline"],cwd=consumer,env=env,check=True)
    r=subprocess.run([args.cargo,"run","--locked","--offline","--quiet"],cwd=consumer,env=env,
        check=True,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(r.stdout,end="")
    if "memory_roundtrip: 384 ordinary typed value/state/trap/fuel cases pass" not in r.stdout:
        raise RuntimeError("missing ordinary case summary")
    check()
    (output/"ordinary-evidence.json").write_text(json.dumps({
        "cargo_version":version,"exit":0,"cases":384,
        **{k:proof[k] for k in files.values()},
        "log_sha256":hashlib.sha256(r.stdout.encode()).hexdigest(),
    },indent=2)+"\n")

if __name__=="__main__":
    main()
