#!/usr/bin/env python3
"""Check ordinary Cargo isolation for the downstream chain proof sidecar."""
from __future__ import annotations
import argparse,hashlib,json,os,subprocess,sys
from pathlib import Path

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("output",type=Path)
    p.add_argument("--cargo",default="cargo")
    a=p.parse_args();out=a.output.resolve();chain=out/"chain";guest=chain/"guest"
    proof=json.loads((out/"evidence.json").read_text())
    identity=proof["identifier"]
    def check():
        for name,expected in identity["ordinary_generated_hashes"].items():
            if sha(guest/name)!=expected:raise RuntimeError("ordinary generated artifact changed")
        for name,expected in identity["artifact_hashes"].items():
            if sha(out/"consumer"/name)!=expected:raise RuntimeError("proof export changed")
    check()
    subprocess.run([sys.executable,str(Path(__file__).with_name("check_ordinary_chain.py")),
        str(chain),"--cargo",a.cargo],check=True)
    consumer=chain/"ordinary-consumer"
    env=dict(os.environ)
    env.update(CARGO_TARGET_DIR=str(chain/"ordinary-target"),CARGO_BUILD_JOBS="1",
               CARGO_INCREMENTAL="0",CARGO_PROFILE_DEV_DEBUG="0")
    meta=json.loads(subprocess.check_output([a.cargo,"metadata","--locked","--offline","--format-version","1"],
        cwd=consumer,env=env,text=True))
    dependencies={pkg["name"]:sorted(d["name"] for d in pkg["dependencies"]) for pkg in meta["packages"]}
    expected={"chain-ordinary-consumer":["igata-guest"],"igata-guest":[]}
    if dependencies!=expected:raise RuntimeError("ordinary Cargo carries unexpected dependencies")
    print("ordinary Cargo dependency graph:",dependencies)
    check()
    ordinary=json.loads((chain/"ordinary-evidence.json").read_text())
    receipt={"status":"ordinary_generated_artifact_and_dependency_isolation_passed",
        "ordinary_dependency_graph":dependencies,
        "ordinary_cargo":ordinary,
        "ordinary_consumer_manifest_sha256":sha(consumer/"Cargo.toml"),
        "ordinary_consumer_lock_sha256":sha(consumer/"Cargo.lock"),
        "actual_artifact_hashes":identity["ordinary_generated_hashes"],
        "proof_only_artifacts_unchanged":True,"ordinary_depends_on_proof_sidecar":False}
    (out/"ordinary-evidence.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print(json.dumps(receipt,indent=2))
if __name__=="__main__":main()
