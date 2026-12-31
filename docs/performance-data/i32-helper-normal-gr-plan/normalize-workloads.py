#!/usr/bin/env python3
"""Actual structural comparison and nonnormalized source byte observation. No timing."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
from normalize import compare
NAMES=('mpy','qjs','graphviz','sqlite3','lua')
SCOPES=('full-module','entry-filtered')
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def tree(path):
    h=hashlib.sha256();entries=[]
    for p in sorted(path.rglob('*')):
        assert not p.is_symlink()
        if p.is_file():
            rel=p.relative_to(path).as_posix();d=sha(p);n=p.stat().st_size
            h.update(rel.encode()+b'\0'+d.encode()+b'\n')
            entries.append([rel,n,d])
        else:assert p.is_dir()
    assert entries
    return {'sha256':h.hexdigest(),'entries':entries,'total_bytes':sum(x[1] for x in entries),'rust_bytes':sum(x[1] for x in entries if x[0].endswith('.rs'))}
def main():
    p=argparse.ArgumentParser()
    for k in ('reference','candidate','inputs','receipt','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();assert not a.out.exists();a.out.mkdir()
    pins={(r['workload'],r['scope']):r for r in (json.loads(x) for x in a.receipt.read_text().splitlines())}
    assert set(pins)=={(n,s) for n in NAMES for s in SCOPES}
    identity={'reference_sha256':sha(a.reference),'candidate_sha256':sha(a.candidate),'input_pins_sha256':sha(a.receipt),'actual_normalization':True,'source_size_only':True,'timed':False,'candidate_adopted':False}
    assert identity['reference_sha256']!=identity['candidate_sha256']
    rows=[]
    with (a.out/'pairs.jsonl').open('x') as log:
        for name in NAMES:
            for scope in SCOPES:
                pin=pins[name,scope];inp=a.inputs/(name+'.wasm')
                assert sha(inp)==pin['input_wasm_sha256'] and inp.stat().st_size==pin['input_wasm_bytes']
                with tempfile.TemporaryDirectory(dir=a.scratch,prefix='actual-structural-') as temp:
                    p=Path(temp);ra=p/'reference';rb=p/'candidate'
                    for exe,out in ((a.reference,ra),(a.candidate,rb)):
                        subprocess.run([exe,'compile',inp,'-o',out,*pin['compile_args']],check=True,timeout=120)
                    ref,cand=tree(ra),tree(rb)
                    structural=compare(ra,rb)
                    assert ref['rust_bytes']==structural['reference_rust_bytes'] and cand['rust_bytes']==structural['candidate_rust_bytes']
                    assert structural['normalized_flat_sha256']==structural['reference_flat_sha256']
                    if scope=='full-module':assert structural['expanded_helper_calls']>0
                    print(json.dumps({'workload':name,'scope':scope,'input_wasm_sha256':pin['input_wasm_sha256'],'input_wasm_bytes':pin['input_wasm_bytes'],'compile_args':pin['compile_args'],'reference_tree':ref,'candidate_tree':cand,'normalized':structural,'source_size_delta_bytes':cand['rust_bytes']-ref['rust_bytes'],'timed':False},sort_keys=True),file=log,flush=True)
                    rows.append({'workload':name,'scope':scope,'wasm_bytes':pin['input_wasm_bytes'],'A_rust_bytes':ref['rust_bytes'],'B_rust_bytes':cand['rust_bytes'],'B_minus_A_bytes':cand['rust_bytes']-ref['rust_bytes'],'expanded_calls':structural['expanded_helper_calls'],'A_tree_sha256':ref['sha256'],'B_tree_sha256':cand['sha256'],'normalized_flat_sha256':structural['normalized_flat_sha256'],'exact_structural_normalization':True})
    assert len(rows)==10
    with (a.out/'summary.json').open('x') as f:print(json.dumps({**identity,'pairs':rows,'pair_count':10,'full_scope_count':5,'all_equivalent':True,'raw_pair_sha256':sha(a.out/'pairs.jsonl')},sort_keys=True,indent=2),file=f)
    print('10 actual unsharded structural equivalence pairs, raw Rust bytes only; no timing/adoption',flush=True)
if __name__=='__main__':main()
