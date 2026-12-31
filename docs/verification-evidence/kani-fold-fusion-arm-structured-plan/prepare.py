#!/usr/bin/env python3
"""Prepare source only. No network, compiler, solver, CI call, or project mutation."""
import argparse,hashlib,json,tomllib
from pathlib import Path
H=lambda b:hashlib.sha256(b).hexdigest()
SRC='4873a7190574a238b7251d3aafa8381e025957230f289c02f61ebe7770e6e864'
ARM='6d4bb189c5a263ab41d6cb32c1acafc614e9d8808e5c28ff3130d8066e7682d2'
MAN='ba5855cfa8cf6123d48b44b48df071677ab874238307a7f7fbabdee85f90abce'
LOCK='43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737'
PARSER='fef67d509e777f18cd3854c71b8ed194dec928860e306f620077d9b7c9b32224'
MARK=b'@EXACT_FOLD_ARM@'
def check(ok,why):
    if not ok:raise ValueError(why)
def replace1(b,a,v):
    check(b.count(a)==1,'not exactly one candidate site');return b.replace(a,v,1)
def material(src,m,lock,t):
    check(H(src)==SRC and H(m)==MAN and H(lock)==LOCK,'wrong compiler, Cargo manifest, or lock')
    mat=tomllib.loads(m.decode());entries=[x for x in tomllib.loads(lock.decode())['package'] if x['name']=='wasmparser']
    check(mat['package']['edition']=='2024' and len(entries)==1 and entries[0]['version']=='0.264.0' and entries[0]['checksum']==PARSER,'wrong parser identity')
    arm=src[4962:5207];check(H(arm)==ARM,'wrong production arm')
    check(src[:4962].endswith(b'LocalGet { local_index } if i > 0 && !starts.contains(&i) => {\n') and src[5207:].startswith(b'                known.clear();'),'wrong surrounding arm')
    variants={'positive':arm,'wrong_selector':replace1(arm,b'prev == local_index',b'prev != local_index'),'wrong_action':replace1(arm,b'LocalTee { local_index };',b'LocalGet { local_index };'),'wrong_metadata':replace1(arm,b'ops[i].0 = Nop;',b'ops[i].0 = Nop; ops[i].3 = !ops[i].3;')}
    code={k:replace1(t,MARK,v) for k,v in variants.items()}
    for n,b in code.items():check(b.count(variants[n])==1 and replace1(b,variants[n],MARK)==t,'non-arm bytes differ')
    return code
def controls(s,m,l,t):
    for a in [(s+b' ',m,l,t),(s,m+b' ',l,t),(s,m,l+b' ',t),(s,m,l,t.replace(MARK,b'')),(s,m,l,t+MARK)]:
        try:material(*a)
        except ValueError:continue
        raise ValueError('incorrectly accepted bad material')
    return ['source','manifest','lock','missing_arm_marker','duplicated_arm_marker']
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--repo',type=Path,required=True);ap.add_argument('--template',type=Path,default=Path(__file__).with_name('candidate.rs.in'));ap.add_argument('--prepare-dir',type=Path);a=ap.parse_args()
    args=((a.repo/'src/fold.rs').read_bytes(),(a.repo/'Cargo.toml').read_bytes(),(a.repo/'Cargo.lock').read_bytes(),a.template.read_bytes())
    code=material(*args);bad=controls(*args)
    if a.prepare_dir:
        a.prepare_dir.mkdir(exist_ok=False,parents=False)
        for n,b in code.items():
            pkg=a.prepare_dir/n;(pkg/'src').mkdir(parents=True)
            (pkg/'Cargo.toml').write_bytes(args[1]);(pkg/'Cargo.lock').write_bytes(args[2]);(pkg/'src/lib.rs').write_bytes(b)
    print(json.dumps({'status':'source_only_not_executed','harness_sha256':{n:H(b) for n,b in code.items()},'source_sha256':SRC,'arm_sha256':ARM,'manifest_sha256':MAN,'lock_sha256':LOCK,'parser_checksum':PARSER,'static_rejections':bad},sort_keys=True))
