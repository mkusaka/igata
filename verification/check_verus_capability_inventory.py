#!/usr/bin/env python3
"""Offline source/receipt/guide inventory checker. It performs no proofs and downloads nothing."""
import argparse,hashlib,html,json,re,sys
from pathlib import Path
GUIDE='05ed59c94e305489677e4ce8aa334fe68d8a2e43828833ed6394e36bdeba787b'
RUST='37709eaba286362e16eecff6a3176c641923c62d9e8fe0b2f5711155a08fab27'
DATA='1e325c44c50509bd8a82f76fd233f7aa34180d1bf74b489570f8cc660e555e88'
PIN='fb5279106582f89d3b3124a4650f55c31780443c'
TREE='1a63c349ecdcdf8766bb02ca297c9faa9de4fcbbc6ff874d9d20b7cd3a27a38d'
ALIASES={19:'patterns-match-if-let-guards',24:'question-mark',32:'equality-inequality',34:'compound-assignment',48:'bitwise-operators',49:'target-width-integers',68:'vec-hash-map-set-deque',82:'standard-trait-subset',83:'debug-and-serde-serialize',88:'std-mutex-rwlock',96:'unsafe-cell'}
IDS={'a','b','b2','c','cpu','ex','d','e','f','s','t','l','k0','h'}
def check(ok,msg):
    if not ok:raise ValueError(msg)
def sha(b):return hashlib.sha256(b).hexdigest()
def expect(x,y,msg):check(x==y,msg)
def structural(d):
    expect(d['schema'],1,'schema');expect(d['upstream']['revision'],PIN,'toolchain pin');expect(d['igata_reference_tree'],TREE,'tree pin')
    expect(d['upstream']['guide']['sha256'],GUIDE,'guide identity');expect(d['upstream']['matrix']['sha256'],RUST,'matrix identity')
    expect(d['igata_reference'],'03bc22d7678cd733fc6c45360db116661901b7af687258c7881ec55d562494e4','reference commit')
    expect(d['counts'],{'linked_unique':158,'unlinked_outline':28,'rust_rows':100,'S':62,'P':23,'U':12,'V':3},'declared counts')
    ev=d['evidence'];expect(set(ev),IDS,'evidence id inventory')
    for pair in ev.values():
        check(len(pair)==4,'pair arity')
        for n,source in ((0,True),(2,False)):
            name=pair[n];digest=pair[n+1];bits=name.split('/')
            check(bits[0]=='verification' and len(bits)>=2 and all(re.fullmatch('[A-Za-z0-9_.-]+',x) and x not in ('.','..') for x in bits),'evidence namespace')
            check(isinstance(digest,str) and re.fullmatch('[0-9a-f]{64}',digest),'evidence digest syntax')
            if not source:check(name.endswith('.json'),'receipt format')
    p=d['profiles'];expect(len(p),42,'profile inventory')
    for k,(state,lanes,refs,why) in p.items():
        check(state and why and re.fullmatch(r'F0[1-7](?:/F0[1-7])*',lanes),'profile fields')
        check(refs=='-' or set(refs.split(','))<=IDS,'profile evidence reference')
        if state=='observed':check(refs!='-','unanchored observed use')
    g=d['guide'];r=d['matrix']
    expect(len(g),186,'guide coverage');expect(len(r),100,'matrix coverage')
    for rows in (g,r):
        lines=[row[0] for row in rows]
        check(all(type(n) is int for n in lines) and lines==sorted(set(lines)),'source line order or duplicate')
    expect(len({row[1] for row in g if row[1]}),158,'guide linked inventory')
    expect(sum(row[1] is None for row in g),28,'outline inventory')
    for row in g:
        if row[1] is None:check(len(row)==4 and row[2]=='PH' and row[3],'outline classification')
        else:check(len(row)==3 and row[2] in p and row[2]!='PH','guide classification')
    expect(len({row[1] for row in r}),100,'feature identifiers')
    expect({s:sum(row[2]==s for row in r) for s in 'SPUV'},{'S':62,'P':23,'U':12,'V':3},'matrix tiers')
    for line,name,up,pro in r:
        check(pro in p,'matrix profile')
        if up=='U':check(pro=='U' and p[pro][0]=='upstream-unavailable','unavailable labelled as use')
        if up=='V':check(pro=='V' and p[pro][0]=='alternative-unproved','vstd alternative mislabelled')
    expect(r[18][1:],['patterns-match-if-let-guards','S','H'],'let-chain exception')
    expect(p['H'][0],'unsupported-instance','actual unsupported mislabelled')
    expect(p['PH'][0],'outline-only','outline status')
def evidence(d,root):
    root=root.resolve(strict=True)
    for pair in d['evidence'].values():
        for k in (0,2):
            f=(root/pair[k]).resolve(strict=True);check(f.is_relative_to(root/'verification') and f.is_file(),'artifact type or scope')
            b=f.read_bytes()
            if k==2:json.loads(b)
            expect(sha(b),pair[k+1],'artifact bytes changed: '+pair[k])
def upstream(d,gb,rb):
    for b,s,q in [(gb,'guide',GUIDE),(rb,'matrix',RUST)]:
        meta=d['upstream'][s];expect(sha(b),q,'upstream bytes');expect(len(b),meta['bytes'],'upstream size')
        expect(hashlib.sha1(b'blob '+str(len(b)).encode()+b'\0'+b).hexdigest(),meta['git_blob'],'upstream git blob')
    links=[]
    for i,line in enumerate(gb.decode().splitlines(),1):
        m=re.fullmatch(r'(?:- )?\[([^\]]+)\]\(([^)]*)\)',line.split('<!--')[0].strip())
        if m:links.append((i,m[2].removeprefix('./').removesuffix('.md') or None,m[1]))
    expect(len(links),len(d['guide']),'upstream guide count')
    for (n,path,title),row in zip(links,d['guide']):
        expect(row[:2],[n,path],'upstream guide identity')
        if path is None:expect(row[3],title,'outline title')
    rt=rb.decode();pairs=list(re.finditer(r'<tr[^>]*>\s*<td>(.*?)</td>\s*<td>(.*?)</td>\s*</tr>',rt,re.S))
    expect(rt.count('<td>'),200,'matrix total cells');expect(len(pairs),len(d['matrix']),'matrix total rows')
    for i,(m,row) in enumerate(zip(pairs,d['matrix']),1):
        clean=lambda s:html.unescape(re.sub('<[^>]*>','',s)).strip()
        name,tier=clean(m[1]),clean(m[2])
        code='S' if tier=='Supported' else 'P' if tier.startswith('Partially supported') else 'U' if tier=='Not supported' else 'V' if tier in ('vstd alternative','vstd alternatives') else None
        slug=ALIASES.get(i,re.sub('[^a-z0-9]+','-',name.lower()).strip('-'))
        expect(row[:3],[1+rt[:m.start()].count('\n'),slug,code],'upstream Rust row identity')
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--repo',type=Path,required=True)
    p.add_argument('--inventory',type=Path);p.add_argument('--guide-index',type=Path);p.add_argument('--rust-features',type=Path)
    a=p.parse_args();check(bool(a.guide_index)==bool(a.rust_features),'provide both pinned documents or neither')
    path=a.inventory or a.repo/'docs/verification-evidence/verus-capability-inventory.json'
    b=path.read_bytes();d=json.loads(b);structural(d);expect(sha(b),DATA,'inventory digest');evidence(d,a.repo)
    if a.guide_index:upstream(d,a.guide_index.read_bytes(),a.rust_features.read_bytes())
    print(json.dumps({'status':'historical_inventory_integrity_only','upstream_documents_replayed':bool(a.guide_index),'guide_links':158,'outline_only':28,'rust_rows':100,'existing_evidence_pairs':14,'new_solver_runs':0},sort_keys=True))
if __name__=='__main__':main()
