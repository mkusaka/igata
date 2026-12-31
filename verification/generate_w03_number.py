#!/usr/bin/env python3
"""Attach a capacity precondition and LE contract to the exact retained W03 load::number."""
import argparse
import hashlib
import json
import re
from pathlib import Path

import check_w03_number as provenance

HERE = Path(__file__).resolve().parent
CRATE = 'igata_w03_number_proof'
LIB = '943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84'
WAT = 'f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da'
COMPILER = '857ebf38f57307fec4c620a89bb443563279f35fe747cfd1309aaed11078fded'
CHECK = '35ce84cd0fd980b0a0a1272d3bbaeebdbe9c28f65389d5771208d1ed31f49c1d'
ACCEPTED = '535991b93e3b6d44dd4937922d5f913a531cda142ec884a273d9d04d96ac24e5'
MATH = 'a7ff96aded651f217ba0bd85d696bbd4d6b05204a8078e3940d0d0429add7724'
PRODUCER = 'ae86710f75e6e59a4d7c453f2f5f110a1b2986c6a37343d32ed0691eed952383'
ARTS = (CRATE+'.vir', 'lib'+CRATE+'.rlib')
CLIENTS = ('w03_number_sidecar_consumer.rs','w03_number_sidecar_consumer_negative.rs')
SHAPE = re.compile(
    rb'    fn (?P<name>[a-z_]+)\((?P<arg>[a-z_]+): &\[u8\]\) -> (?P<ret>u(?P<bits>[0-9]+)) \{\n'
    rb'        let mut (?P<buf>[a-z_]+) = \[(?P<fill>[0-9]+); (?P<cap>[0-9]+)\];\n'
    rb'        (?P=buf)\[\.\.(?P=arg)\.len\(\)\]\.copy_from_slice\((?P=arg)\);\n'
    rb'        (?P=ret)::from_le_bytes\((?P=buf)\)\n    \}\n')
WRAP = b"""
pub fn read_checked(bytes:&[u8])->(r:u64)
    requires bytes@.len()<=8,
    ensures r==value(bytes@),
{ number(bytes) }
pub proof fn four_bytes(a:u8,b:u8,c:u8,d:u8)
    ensures value(seq![a,b,c,d]) == (a as u64 | ((b as u64)<<8u64) | ((c as u64)<<16u64) | ((d as u64)<<24u64)),
{
    let s=seq![a,b,c,d];let q=padded(s);
    assert(q =~= seq![a,b,c,d,0u8,0u8,0u8,0u8]);
    assert(q[0]==a && q[1]==b && q[2]==c && q[3]==d);
    assert(q[4]==0 && q[5]==0 && q[6]==0 && q[7]==0);
    let h=(a as u64) | ((b as u64)<<8u64) | ((c as u64)<<16u64) | ((d as u64)<<24u64);
    assert((h | (0u64<<32u64) | (0u64<<40u64) | (0u64<<48u64) | (0u64<<56u64))==h) by(bit_vector);
}
"""
def sha(data):
    return hashlib.sha256(data).hexdigest()
def need(x,m):
    if not x: raise ValueError(m)
def canonical(x):
    return (json.dumps(x,sort_keys=True,separators=(',',':'))+'\n').encode()
def create(p,b):
    with p.open('xb') as f: f.write(b)
def files(d):
    need(d.is_dir() and not d.is_symlink(),'not a real directory')
    items=list(d.iterdir());need(all(x.is_file() and not x.is_symlink() for x in items),'unexpected file type')
    return {x.name:sha(x.read_bytes()) for x in items}
def annotate(raw):
    m=SHAPE.fullmatch(raw)
    need(m is not None,'unsupported input, buffer, copy or endian shape')
    width=int(m['bits']); capacity=int(m['cap'])
    need(width==64 and capacity==width//8 and m['fill']==b'0','width/capacity or padding policy mismatch')
    need(sha(raw)==provenance.RAW_SHA,'unknown historical helper identity')
    a,b=m['arg'],m['buf'];i,j=m.span('ret')
    begin=b'(r: '
    end=(b')\n        requires '+a+b'@.len()<='+str(capacity).encode()+b',\n'
         b'        ensures r==value('+a+b'@),\n')
    ghost=b'        proof { conversion_bridge('+b+b'@); }\n'
    tail=b'        '+m['ret']+b'::from_le_bytes('+b+b')'
    out=raw[:i]+begin+m['ret']+end+raw[j:]
    need(out.count(tail)==1,'unsupported return expression')
    out=out.replace(tail,ghost+tail,1)
    need(out.replace(begin,b'',1).replace(end,b'',1).replace(ghost,b'',1)==raw,'ghost erasure mismatch')
    return out
def identity(actual):
    need(actual==LIB,'wrong emitted library digest')
def plan():
    return {'crate':CRATE,'wasm':WAT,'compiler':COMPILER,'emitted_lib':LIB,'fragment':provenance.RAW_SHA,
            'producer':PRODUCER,'math_source':MATH,'max_slice_len':8,'result_bits':64}
def generate(guest,expected,out,receipt=None):
    identity(expected);need(sha((HERE/'check_w03_number.py').read_bytes())==CHECK,'checker mismatch')
    provenance.check(guest,receipt)
    src=(guest/provenance.FILE).read_bytes();need(sha(src)==expected,'guest identity')
    raw=src[provenance.START:provenance.END];inner=annotate(raw)
    accepted=(HERE/'w03_number.rs').read_bytes();base=(HERE/'w03_seed_frame.rs').read_bytes()
    need(sha(accepted)==ACCEPTED and sha(base)==MATH,'proof dependency changed')
    i=accepted.index(b'    fn number(')
    need(accepted[i:i+len(inner)]==inner,'automatic contract disagrees with independently verified shape')
    producer=accepted[:i]+inner+WRAP+b'} // verus!\n'
    need(sha(producer)==PRODUCER,'producer identity mismatch')
    need(not out.exists() and guest.resolve()!=out.resolve() and guest.resolve() not in out.resolve().parents,'output must be fresh and outside guest')
    out.mkdir();create(out/'producer.rs',producer);create(out/'w03_seed_frame.rs',base)
    create(out/'plan.json',canonical(plan()))
    return plan()
def seal(prod,client,manifest):
    need(files(prod)=={'producer.rs':PRODUCER,'w03_seed_frame.rs':MATH,'plan.json':sha(canonical(plan()))},'unapproved source inventory')
    a=files(client);need(set(a)==set(ARTS),'extra file or missing binary')
    m=canonical({'schema':1,'plan':plan(),'artifacts':a});create(manifest,m);return sha(m)
def validate(raw,expected,a):
    need(sha(raw)==expected,'manifest identity mismatch')
    m=json.loads(raw);need(set(a)==set(ARTS) and m=={'schema':1,'plan':plan(),'artifacts':a} and canonical(m)==raw,'artifact or pinned producer profile mismatch')
def prepare(client,m,i):
    validate(m.read_bytes(),i,files(client))
    for n in CLIENTS: create(client/n,(HERE/n).read_bytes())
    need(set(files(client))==set(ARTS+CLIENTS),'unexpected downstream dependency')
def controls(guest,m,i,client):
    raw=(guest/provenance.FILE).read_bytes()[provenance.START:provenance.END]
    annotate(raw);a=files(client);data=m.read_bytes();validate(data,i,a)
    wrong=canonical({'schema':1,'plan':{**plan(),'math_source':'0'*64},'artifacts':a})
    tests=[
        ('wrong-emission',lambda:identity('0'*64)),
        ('capacity-nine',lambda:annotate(raw.replace(b'[0; 8]',b'[0; 9]'))),
        ('nonzero-fill',lambda:annotate(raw.replace(b'[0; 8]',b'[1; 8]'))),
        ('different-endian',lambda:annotate(raw.replace(b'from_le_bytes',b'from_be_bytes'))),
        ('wrong-slice-type',lambda:annotate(raw.replace(b'&[u8]',b'&[u16]'))),
        ('extra-statement',lambda:annotate(raw.replace(b'        u64::',b'        x[0]=0;\n        u64::'))),
        ('renamed-same-grammar',lambda:annotate(raw.replace(b'number(',b'word('))),
        ('stale-bundle',lambda:validate(data,'1'*64,a)),
        ('changed-proof-identity',lambda:validate(data,i,{**a,ARTS[0]:'0'*64})),
        ('producer-source-in-client',lambda:validate(data,i,{**a,'producer.rs':PRODUCER})),
        ('wrong-self-consistent-math',lambda:validate(wrong,sha(wrong),a)),
    ]
    checked=[]
    for n,f in tests:
        try:f()
        except ValueError:checked.append(n)
        else: raise ValueError('false acceptance: '+n)
    return checked
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ss=ap.add_subparsers(dest='cmd',required=True)
    g=ss.add_parser('generate');g.add_argument('guest',type=Path);g.add_argument('expected');g.add_argument('out',type=Path);g.add_argument('--receipt',type=Path)
    b=ss.add_parser('seal');b.add_argument('prod',type=Path);b.add_argument('client',type=Path);b.add_argument('manifest',type=Path)
    h=ss.add_parser('prepare-consumer');h.add_argument('client',type=Path);h.add_argument('manifest',type=Path);h.add_argument('identity')
    c=ss.add_parser('controls');c.add_argument('guest',type=Path);c.add_argument('manifest',type=Path);c.add_argument('identity');c.add_argument('client',type=Path)
    a=ap.parse_args()
    if a.cmd=='generate':print(generate(a.guest,a.expected,a.out,a.receipt))
    elif a.cmd=='seal':print(seal(a.prod,a.client,a.manifest))
    elif a.cmd=='prepare-consumer':prepare(a.client,a.manifest,a.identity);print('checked source-free client ready')
    else:print(controls(a.guest,a.manifest,a.identity,a.client))
