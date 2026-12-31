#!/usr/bin/env python3
"""Export a verified actual-chain sidecar and verify an independent consumer.

No ordinary generated crate or manifest is edited. The sidecar's Runtime
is the explicit no-interruption model, not a proof of Instance::export_chain.
"""
from __future__ import annotations
import argparse
import json
import pathlib
import re
import subprocess
import sys

sys.dont_write_bytecode=True
from verify_chain import HERE, LEAF_SIG, DISPATCH_SIG, digest, function_parts, overlay, replace_once
from verify_chain import run as prove_chain

def check_files(directory, hashes):
    for name, expected in hashes.items():
        path=directory/name
        if not path.is_file() or digest(path.read_bytes())!=expected:
            raise RuntimeError(f"artifact digest mismatch: {name}")

def check_identity(identity_file, guest, compiler, wat):
    identity = json.loads(identity_file.read_text())
    if digest(compiler.read_bytes()) != identity["compiler_sha256"]:
        raise RuntimeError("actual compiler digest mismatch")
    if digest(wat.read_bytes()) != identity["input_wat_sha256"]:
        raise RuntimeError("actual input WAT digest mismatch")
    check_files(guest, identity["ordinary_generated_hashes"])
    check_files(identity_file.parent, identity["artifact_hashes"])
    return identity

def result(verus, cmd, cwd, logfile, expected=None, timeout=120):
    p=subprocess.run([str(verus),*cmd],cwd=cwd,timeout=timeout,text=True,
        stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
    print(p.stdout,end="")
    logfile.write_text(p.stdout)
    match=re.search(r"verification results:: (\d+) verified, (\d+) errors",p.stdout)
    if not match:
        raise RuntimeError("missing verifier result (not a proof)")
    verified,errors=map(int,match.groups())
    headings=[s for s in re.findall(r"^error: (.+)$",p.stdout,re.M)
              if not s.startswith("aborting due to")]
    if expected is None:
        if p.returncode!=0 or verified==0 or errors!=0 or headings:
            raise RuntimeError("positive proof failed")
    else:
        heading, marker = expected
        if (p.returncode!=1 or errors!=1 or headings!=[heading]
            or cmd[-1] not in p.stdout or marker not in p.stdout):
            raise RuntimeError("consumer negative rejected unexpected proof obligation")
    return {"exit":p.returncode,"verified":verified,"errors":errors,
        "diagnostics":headings,"log_sha256":digest(p.stdout.encode())}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--igata-bin",type=pathlib.Path,required=True)
    p.add_argument("--verus",type=pathlib.Path,required=True)
    p.add_argument("--semantics",type=pathlib.Path,default=HERE/"wasm_semantics.rs")
    p.add_argument("--output",type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120)
    a=p.parse_args();a.igata_bin=a.igata_bin.resolve(strict=True)
    a.verus=a.verus.resolve(strict=True);a.semantics=a.semantics.resolve(strict=True)
    out=a.output.resolve();out.mkdir(parents=True,exist_ok=False)
    chain=out/"chain"
    # Regenerate, prove positive and reject the original wrong-value/fuel
    # candidates before producing reusable proof metadata.
    prove_chain(a,chain)
    chain_evidence=json.loads((chain/"evidence.json").read_text())
    guest=chain/"guest"
    ordinary_hashes={n:digest((guest/n).read_bytes()) for n in
        ("src/part0.rs","src/lib.rs","src/runtime.rs","Cargo.toml")}
    if (ordinary_hashes["src/part0.rs"]!=chain_evidence["emitted_part_sha256"]
        or ordinary_hashes["Cargo.toml"]!=chain_evidence["ordinary_manifest_sha256"]):
        raise RuntimeError("positive proof and ordinary output identities disagree")
    part=(guest/"src/part0.rs").read_text()
    leaf=function_parts(part,LEAF_SIG);dispatch=function_parts(part,DISPATCH_SIG)
    original=(chain/"proof/chain_positive.rs").read_text()
    reconstructed=overlay((HERE/"chain_template.rs").read_text(),leaf,dispatch)
    if original!=reconstructed:
        raise RuntimeError("verified proof copy differs from actual body's generated overlay")
    producer=out/"producer";producer.mkdir()
    # Only expose the proof module; preserve executable bodies/contracts.
    sidecar=replace_once(original,"mod wasm_semantics;","pub mod wasm_semantics;")
    if replace_once(sidecar,"pub mod wasm_semantics;","mod wasm_semantics;")!=original:
        raise RuntimeError("sidecar changed the proved overlay")
    (producer/"chain_proof.rs").write_text(sidecar)
    (producer/"wasm_semantics.rs").write_bytes(a.semantics.read_bytes())
    if digest((producer/"wasm_semantics.rs").read_bytes())!=chain_evidence["independent_semantics_sha256"]:
        raise RuntimeError("independent semantics hash mismatch")
    exported=result(a.verus,["--crate-type","lib","--crate-name","igata_chain_proof",
        "--num-threads","1","--no-cheating","--export","igata_chain_proof.vir","--compile",
        "-o","libigata_chain_proof.rlib","chain_proof.rs"],producer,
        producer/"export.log",timeout=a.timeout)
    if exported["verified"]!=chain_evidence["results"]["chain_positive"]["verified"]:
        raise RuntimeError("export proof count differs from exact producer proof")
    artifact_names=("igata_chain_proof.vir","libigata_chain_proof.rlib")
    artifact_hashes={n:digest((producer/n).read_bytes()) for n in artifact_names}
    # Independent consumer stage: no producer Rust source is available here.
    downstream=out/"consumer";downstream.mkdir()
    for name in artifact_names:
        (downstream/name).write_bytes((producer/name).read_bytes())
    identity={"compiler_sha256":chain_evidence["igata_binary_sha256"],
        "input_wat_sha256":chain_evidence["input_wat_sha256"],
        "ordinary_generated_hashes":ordinary_hashes,
        "independent_semantics_sha256":chain_evidence["independent_semantics_sha256"],
        "exact_verified_overlay_sha256":digest(original.encode()),
        "exported_sidecar_source_sha256":digest(sidecar.encode()),
        "artifact_hashes":artifact_hashes}
    (downstream/"identity.json").write_text(json.dumps(identity,indent=2)+"\n")
    identity_file=downstream/"identity.json"
    wat_file=chain/"chain.wat"
    if check_identity(identity_file,guest,a.igata_bin,wat_file)!=identity:
        raise RuntimeError("independent consumer manifest identity differs")
    # A digest failure is a separate artifact-selection negative, not an
    # attempted solver proof. Corrupt only a temporary copy of the metadata.
    bad=out/"tampered-copy";bad.mkdir()
    (bad/"igata_chain_proof.vir").write_bytes((downstream/"igata_chain_proof.vir").read_bytes()+b"x")
    (bad/"libigata_chain_proof.rlib").write_bytes((downstream/"libigata_chain_proof.rlib").read_bytes())
    (bad/"identity.json").write_bytes(identity_file.read_bytes())
    try:
        check_identity(bad/"identity.json",guest,a.igata_bin,wat_file)
    except RuntimeError as e:
        if "artifact digest mismatch: igata_chain_proof.vir" not in str(e):
            raise
        tamper="rejected_before_import"
    else:
        raise RuntimeError("tampered proof export was accepted")
    # Independently reject an altered ordinary generated artifact before
    # importing the valid proof sidecar. Do not modify the real guest.
    changed_guest=out/"tampered-guest"
    for name in ordinary_hashes:
        path=changed_guest/name
        path.parent.mkdir(parents=True,exist_ok=True)
        original=(guest/name).read_bytes()
        path.write_bytes(original + b" " if name=="src/part0.rs" else original)
    try:
        check_identity(identity_file,changed_guest,a.igata_bin,wat_file)
    except RuntimeError as e:
        if "artifact digest mismatch: src/part0.rs" not in str(e):raise
        tampered_guest="rejected_before_import"
    else:
        raise RuntimeError("changed ordinary generated artifact accepted")
    base=(HERE/"downstream_chain_consumer.rs").read_text()
    candidates={
        "positive":(base,None),
        "wrong_fuel_claim":(replace_once(base,"final(rt).fuel == old(rt).fuel - 20",
            "final(rt).fuel == old(rt).fuel - 19"),
            ("postcondition not satisfied","final(rt).fuel == old(rt).fuel - 19")),
        "wrong_frame":(replace_once(base,"old(x)@.len() == 3","old(x)@.len() == 2"),
            ("precondition not satisfied","verify_chain(rt, x, hi, base)?;")),
    }
    results={}
    for name,(source,expected) in candidates.items():
        file=downstream/f"{name}.rs";file.write_text(source)
        check_identity(identity_file,guest,a.igata_bin,wat_file)
        results[name]=result(a.verus,["--crate-type","lib","--num-threads","1",
            "--no-cheating","--import","igata_chain_proof=igata_chain_proof.vir",
            "--extern","igata_chain_proof=libigata_chain_proof.rlib",file.name],
            downstream,file.with_suffix(".log"),expected,a.timeout)
        if name!="positive" and results[name]["verified"]!=results["positive"]["verified"]-1:
            raise RuntimeError("consumer negative count mismatch")
    check_identity(identity_file,guest,a.igata_bin,wat_file)
    evidence={
        "scope":"actual emitted chain sidecar contracts reused via independently verified Verus cross-crate metadata; no-interruption Runtime model",
        "native_Instance_export_chain_refinement":"unproved",
        "ordinary_manifest_and_sources_unchanged":True,
        "identifier":identity,
        "producer_export":exported,"downstream_results":results,
        "tampered_proof_metadata_negative":tamper,
        "tampered_ordinary_artifact_negative":tampered_guest,
        "consumer_imports_only":["igata_chain_proof.vir","libigata_chain_proof.rlib"],
        "verifier_version":subprocess.check_output([str(a.verus),"--version"],text=True).strip(),
    }
    (out/"evidence.json").write_text(json.dumps(evidence,indent=2)+"\n")
    print(json.dumps(evidence,indent=2))
if __name__=="__main__":main()
