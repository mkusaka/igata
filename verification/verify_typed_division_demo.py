#!/usr/bin/env python3
"""Replay the decoder, unsupported, preparation and actual named division proof cut."""
from __future__ import annotations
import argparse,json,pathlib,sys,tempfile,types
sys.dont_write_bytecode=True
from verify_typed_division import run
from verify_typed_scalar import put
from verify_chain import digest
HERE=pathlib.Path(__file__).resolve().parent
def validate(prep,actual,unsupported):
    if prep["status"]!="prepared_not_verified" or actual["status"]!="verified_named_typed_division_artifact" or unsupported["status"]!="unsupported_input" or unsupported["compiler_invoked"] or unsupported["solver_invoked"]:raise RuntimeError("named division preparation or unsupported scope gate differs")
    for key in prep:
        if key not in ("status","dispatchers") and prep[key]!=actual[key]:raise RuntimeError("named division preparation identity differs: "+key)
    if len(actual["functions"])!=7 or len(actual["dispatchers"])!=6 or len(actual["binding_negative_controls"])!=7:raise RuntimeError("named division mapping controls absent")
    alias=next(f for f in actual["functions"] if f["export"]=="AgainNarrow")
    if alias["index"]!=6 or alias["dispatcher_index"]!=0:raise RuntimeError("named division alias mismatch")
    if set(prep["dispatchers"])!=set(actual["dispatchers"]):raise RuntimeError("named division dispatcher inventory differs")
    for k,row in prep["dispatchers"].items():
        r=actual["dispatchers"][k]
        if any(row[f]!=r[f] for f in row if f!="results"):raise RuntimeError("prepared named division candidate differs")
        expected={"positive","wrong_value","wrong_trap","wrong_fuel"}
        if r["canonical_op"].endswith("div_s"):expected.add("wrong_overflow")
        rs=r["results"];pos=rs["positive"]
        if set(rs)!=expected or pos["exit"]!=0 or pos["errors"]!=0 or pos["verified"]!=(16 if "wrong_overflow" in expected else 6):raise RuntimeError("actual named division producer result differs")
        if any(rs[n]["exit"]!=1 or rs[n]["errors"]!=1 or rs[n]["verified"]!=pos["verified"]-1 or not rs[n]["expected_diagnostic"] for n in expected-{"positive"}):raise RuntimeError("named division negative gate differs")
    return True
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ("igata-bin","source-proof","verus","output"):p.add_argument("--"+n,type=pathlib.Path,required=True)
    p.add_argument("--timeout",type=int,default=120);p.add_argument("--min-free-bytes",type=int,default=0);p.add_argument("--pause-file",type=pathlib.Path);a=p.parse_args()
    for n in ("igata_bin","source_proof","verus","output","pause_file"):
        if getattr(a,n) is not None:setattr(a,n,getattr(a,n).resolve())
    out=a.output
    with tempfile.TemporaryDirectory(dir=out.parent,prefix="typed-division-control-") as t:
        t=pathlib.Path(t)
        good=t/"demo.wasm";bad=t/"unsupported.wasm"
        good.write_bytes(bytes.fromhex((HERE/"typed_division_demo.wasm.hex").read_text()));bad.write_bytes(bytes.fromhex((HERE/"typed_division_unsupported.wasm.hex").read_text()))
        def args(inp,out,prepare):return types.SimpleNamespace(**{**vars(a),"input_wasm":inp,"output":out,"prepare_only":prepare})
        if run(args(bad,t/"unsupported",True))!=2 or (t/"unsupported/guest").exists():raise RuntimeError("unsupported input reached compiler")
        if run(args(good,t/"prepared",True))!=0 or run(args(good,out,False))!=0:raise RuntimeError("named division prepare/actual failure")
        unsupported=json.loads((t/"unsupported/unsupported.json").read_text());prep=json.loads((t/"prepared/evidence.json").read_text());actual=json.loads((out/"evidence.json").read_text())
        validate(prep,actual,unsupported);put(out/"preparation-control.json",prep);put(out/"unsupported-control.json",unsupported)
    print("VERIFIED named division artifact with independent decoder and all identity/negative controls")
if __name__=="__main__":main()
