#!/usr/bin/env python3
"""Materialize prospective F36 Rust sources only; no Cargo, Kani or Verus execution."""
from pathlib import Path
import argparse,hashlib,json
PLAN='e69213679be5f2c144f59afc8f723dae3c7f2bb426c526c5b94ce361429482fa'
TEMPLATE='f8678cde12faaa23a0ecea02cd30554f21a199b46e78f0e6ed6385d7d51d0968'
AL=b'@ACTUAL_INSTRUCTION_ALIAS@';FN=b'@ACTUAL_COPIES_FN@'
H=lambda b:hashlib.sha256(b).hexdigest()
def ok(b,s):
    if not b:raise ValueError(s)
def derive(s,m,l,t,p):
    ok(H(p)==PLAN,'plan');d=json.loads(p);ok(H(s)==d['file_sha256'],'fold source')
    ok(H(m)==d['sources']['Cargo.toml'] and H(l)==d['sources']['Cargo.lock'],'Cargo identity')
    ok(t.count(AL)==t.count(FN)==1,'template markers');ok(H(t)==TEMPLATE,'template bytes')
    lo,hi=d['range'];f=s[lo:hi];alias=d['alias'].encode()
    ok(H(f)==d['positive_sha256'] and f.startswith(b'fn copies(') and f.endswith(b'\n}'),'actual function')
    ok(s.count(alias)==1 and H(alias)==d['alias_sha256'],'actual alias')
    ok(s.count(b'use std::collections::{BTreeMap, BTreeSet};')==1 and s.count(b'use wasmparser::Operator::{self, *};')==1,'actual import boundary')
    parts={'positive':f}
    for n,v in d['mutants'].items():
        x,y,i=v['old'].encode(),v['new'].encode(),v['offset']
        ok(f.count(x)==1 and f[i:i+len(x)]==x,'mutant site');a=f[:i]+y+f[i+len(x):]
        ok(H(a)==v['sha256'] and a[:i]+x+a[i+len(y):]==f,'mutant byte identity');parts[n]=a
    src={}
    for n,a in parts.items():
        v=t.replace(AL,alias).replace(FN,a)
        ok(v.count(alias)==v.count(a)==1 and v.replace(a,FN,1).replace(alias,AL,1)==t,'outside-function drift');src[n]=v
    ok(len(src)==6 and len({H(x) for x in src.values()})==6,'variant inventory')
    return src
def control(s,m,l,t,p):
    bad=[]
    for name,expected,args in [
        ('different source','fold source',(s+b' ',m,l,t,p)),('wrong manifest','Cargo identity',(s,m+b' ',l,t,p)),
        ('wrong lock','Cargo identity',(s,m,l+b' ',t,p)),('missing function','template markers',(s,m,l,t.replace(FN,b''),p)),
        ('repeated alias','template markers',(s,m,l,t+AL,p)),('wrong interpreter','template bytes',(s,m,l,t+b' ',p)),
        ('changed admissible domain','plan',(s,m,l,t,p+b' '))]:
        try:derive(*args)
        except ValueError as exc:
            if str(exc)!=expected:raise
            bad.append(name);continue
        raise RuntimeError('unexpected admission: '+name)
    return bad
def main():
    cli=argparse.ArgumentParser(description=__doc__);cli.add_argument('--repo',required=True,type=Path)
    cli.add_argument('--plan',type=Path,default=Path(__file__).with_name('fold-copies-bounded-plan.json'))
    cli.add_argument('--template',type=Path,default=Path(__file__).with_name('fold-copies-bounded.rs.in'))
    cli.add_argument('--prepare-dir',type=Path,help='optional new isolated packages, sources only');a=cli.parse_args()
    args=((a.repo/'src/fold.rs').read_bytes(),(a.repo/'Cargo.toml').read_bytes(),(a.repo/'Cargo.lock').read_bytes(),a.template.read_bytes(),a.plan.read_bytes())
    variants=derive(*args);rejected=control(*args)
    if a.prepare_dir:
        a.prepare_dir.mkdir(exist_ok=False)
        for n,v in variants.items():
            d=a.prepare_dir/n;(d/'src').mkdir(parents=True,exist_ok=False)
            (d/'src/lib.rs').write_bytes(v);(d/'Cargo.toml').write_bytes(args[1]);(d/'Cargo.lock').write_bytes(args[2])
    print(json.dumps({'status':'source_only_not_rust_or_kani_execution','template_sha256':TEMPLATE,'plan_sha256':PLAN,'generated_full_source_sha256':{n:H(v) for n,v in variants.items()},'static_rejections':rejected,'ordinary_runs':0,'kani_runs':0},sort_keys=True))
if __name__=='__main__':main()
