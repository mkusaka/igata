#!/usr/bin/env python3
"""Opt-in verification-only adapter for one pinned stateful historical emitted helper."""
import argparse
import hashlib
import json
import re
from pathlib import Path

import check_w03_debit as pinned
HERE = Path(__file__).resolve().parent
CRATE = 'igata_w03_debit_proof'
LIB = '943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84'
RUNTIME = '943d3aac91933ad911dfb4ee7c06e1fb5e0ca7a1a9dccadb66223fb8895e90cc'
CHECK = 'e119136097fb1b6e6d0d38c6b181db811a4d37a8cca9409a32fb4dbbc558cb96'
FRAGMENT = '735a3fe449552abdf1b38d5dc793db71879a701943e47da56a86d11a7a24c959'
WAT = 'f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da'
COMPILER = '857ebf38f57307fec4c620a89bb443563279f35fe747cfd1309aaed11078fded'
PRODUCER = '35d1d5e281b1a903e60920674508027a22f8c967787660dab92d313f9dd0f4a4'
FILES = (CRATE+'.vir','lib'+CRATE+'.rlib')
CLIENTS = ('w03_debit_sidecar_consumer.rs','w03_debit_sidecar_consumer_negative.rs')
SHAPE = re.compile(
    rb'fn (?P<fn>[a-z_]+)\((?P<state>[a-z_]+): &mut usize, (?P<cost>[a-z_]+): usize\) -> (?P<result>R<\(\)>) \{\n'
    rb'    \*(?P=state) = (?P=state)\.checked_sub\((?P=cost)\)\.ok_or\((?P<trap>[A-Z_]+)\)\?;\n'
    rb'    Ok\(\(\)\)\n\}\n'
)
POLICY = b"""
pub open spec fn transition(start:usize,cost:usize,end:usize,r:Result<(),Trap>)->bool {
    if cost<=start {r.is_ok() && end as int==start as int-cost as int}
    else {r matches Err(Trap::ResourceLimitExceeded) && end==start}
}
pub proof fn classify(start:usize,cost:usize,end:usize,r:Result<(),Trap>)
    requires transition(start,cost,end,r),
    ensures cost<=start ==> r.is_ok() && end as int==start as int-cost as int,
        cost>start ==> (r matches Err(Trap::ResourceLimitExceeded)) && end==start,
{}
"""
need, sha = pinned.need, pinned.sha

def canonical(x):
    return (json.dumps(x,sort_keys=True,separators=(',',':'))+'\n').encode()

def inputs(lib,runtime):
    need(lib == LIB and runtime == RUNTIME, 'stale emitted identity')

def annotate(raw):
    m=SHAPE.fullmatch(raw)
    need(m is not None,'unsupported mutable parameter, checked subtraction or early-exit shape')
    need(m['trap']==b'LIMIT','unsupported error policy')
    need(sha(raw)==FRAGMENT,'unrecognized fragment identity')
    b,c=m['state'],m['cost']
    pre=b'(r: '
    post=b')\n    requires true,\n    ensures transition(*old('+b+b'),'+c+b',*final('+b+b'),r),\n'
    i,j=m.span('result')
    modified=raw[:i]+pre+m['result']+post+raw[j:]
    need(modified.replace(pre,b'',1).replace(post,b'',1)==raw,'ghost erasure changed input')
    wrap=(b'pub fn verified_debit(b:&mut usize,cost:usize)->(r:Result<(),Trap>)\n'
          b'    requires true,\n    ensures transition(*old(b),cost,*final(b),r),\n'
          b'{ '+m['fn']+b'(b,cost) }\n')
    return modified,wrap

def generate(guest,expected_lib,expected_runtime,out,receipt=None):
    inputs(expected_lib,expected_runtime)
    need(sha((HERE/'check_w03_debit.py').read_bytes())==CHECK,'historical checker identity')
    pinned.check(guest,receipt)
    parts={}
    for k,(n,i,j,h) in pinned.ROWS.items():
        b=(guest/n).read_bytes()[i:j]
        need(sha(b)==h,'wrong declaration or function: '+k)
        parts[k]=b
    f,w=annotate(parts['debit'])
    code=b'use vstd::prelude::*;\nverus! {\n'+parts['trap']+parts['result']+parts['limit']+POLICY+f+w+b'} // verus!\n'
    need(sha(code)==PRODUCER,'unsupported generated producer')
    need(not out.exists() and guest.resolve() not in out.resolve().parents,'output must be fresh and outside guest')
    plan={'crate':CRATE,'wasm':WAT,'compiler':COMPILER,'lib':LIB,'runtime':RUNTIME,'fragment':FRAGMENT,'producer':sha(code)}
    out.mkdir()
    (out/'producer.rs').write_bytes(code)
    (out/'plan.json').write_bytes(canonical(plan))
    return plan

def manifest(plan,files):
    expected={'crate':CRATE,'wasm':WAT,'compiler':COMPILER,'lib':LIB,'runtime':RUNTIME,'fragment':FRAGMENT,'producer':PRODUCER}
    need(plan==expected and set(files)==set(FILES),'unrecognized producer profile or artifacts')
    return {'schema':1,'plan':plan,'artifacts':files}

def inventory(directory):
    need(directory.is_dir() and not directory.is_symlink(),'unexpected artifact directory')
    items=list(directory.iterdir())
    need(all(x.is_file() and not x.is_symlink() for x in items),'unexpected file type')
    return {x.name:sha(x.read_bytes()) for x in items}

def seal(source,binaries,dest):
    need(not dest.exists() and sha((source/'producer.rs').read_bytes())==PRODUCER,'stale producer or existing manifest')
    files=inventory(binaries)
    data=canonical(manifest(json.loads((source/'plan.json').read_bytes()),files))
    with dest.open('xb') as out: out.write(data)
    return sha(data)

def check_bundle(data,identity,files):
    need(sha(data)==identity,'wrong package identity')
    m=json.loads(data)
    need(m==manifest(m['plan'],files),'artifact mismatch')
    need(canonical(m)==data,'noncanonical manifest')

def prepare_consumer(binaries,manifest_file,identity):
    # Validate in place: only the .vir/.rlib emitted into this independent directory
    # may be present. Producer source is neither copied nor symlinked here.
    check_bundle(manifest_file.read_bytes(),identity,inventory(binaries))
    need(all((HERE/n).is_file() and not (HERE/n).is_symlink() for n in CLIENTS),'missing consumer sources')
    for n in CLIENTS:
        with (binaries/n).open('xb') as out: out.write((HERE/n).read_bytes())
    need(set(inventory(binaries))==set(FILES+CLIENTS),'nonisolated consumer')

def controls(guest,manifest_file,identity,binaries):
    d=manifest_file.read_bytes(); files=inventory(binaries)
    check_bundle(d,identity,files)
    n,i,j,_=pinned.ROWS['debit']; orig=(guest/n).read_bytes()[i:j]
    annotate(orig); plan=json.loads(d)['plan']
    bad=[
        ('stale-lib',lambda:inputs('0'*64,RUNTIME)),
        ('stale-runtime',lambda:inputs(LIB,'0'*64)),
        ('immutable-reference',lambda:annotate(orig.replace(b'&mut usize',b'&usize'))),
        ('wrong-early-return',lambda:annotate(orig.replace(b'.ok_or(LIMIT)?;',b'.unwrap_or(0);'))),
        ('extra-state-write',lambda:annotate(orig.replace(b'    Ok(())',b'    *budget=0;\n    Ok(())'))),
        ('unknown-error-binding',lambda:annotate(orig.replace(b'LIMIT',b'OTHER'))),
        ('same-shape-unknown-identity',lambda:annotate(orig.replace(b'budget',b'balance'))),
        ('stale-manifest',lambda:check_bundle(d,'0'*64,files)),
        ('changed-vir-digest',lambda:check_bundle(d,identity,{**files,FILES[0]:'0'*64})),
        ('producer-source-in-inventory',lambda:check_bundle(d,identity,{**files,'producer.rs':PRODUCER})),
        ('different-self-consistent-producer',lambda:manifest({**plan,'producer':'0'*64},files)),
    ]
    found=[]
    for label,op in bad:
        try: op()
        except ValueError: found.append(label)
        else: raise ValueError('negative control accepted: '+label)
    return found

if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__)
    s=ap.add_subparsers(dest='action',required=True)
    g=s.add_parser('generate');g.add_argument('guest',type=Path);g.add_argument('lib');g.add_argument('runtime');g.add_argument('out',type=Path);g.add_argument('--receipt',type=Path)
    b=s.add_parser('seal');b.add_argument('producer',type=Path);b.add_argument('binaries',type=Path);b.add_argument('manifest',type=Path)
    h=s.add_parser('prepare-consumer');h.add_argument('binaries',type=Path);h.add_argument('manifest',type=Path);h.add_argument('identity')
    c=s.add_parser('controls');c.add_argument('guest',type=Path);c.add_argument('manifest',type=Path);c.add_argument('identity');c.add_argument('binaries',type=Path)
    a=ap.parse_args()
    if a.action=='generate': print(json.dumps(generate(a.guest,a.lib,a.runtime,a.out,a.receipt)))
    elif a.action=='seal': print(seal(a.producer,a.binaries,a.manifest))
    elif a.action=='prepare-consumer': prepare_consumer(a.binaries,a.manifest,a.identity);print('source-free client ready')
    else: print(json.dumps(controls(a.guest,a.manifest,a.identity,a.binaries)))
