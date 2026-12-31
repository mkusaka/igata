#!/usr/bin/env python3
"""Attach derived proof text to one exact, pre-existing countdown fragment; never regenerate a guest."""
from pathlib import Path
import argparse,hashlib,json,re,sys
sys.dont_write_bytecode=True
from generate_countdown_loop_invariant import derive
H=lambda b:hashlib.sha256(b).hexdigest()
def req(b,s):
    if not b:raise ValueError(s)
I='3a11c60176a2f0d3553f58635099a5f5b75aef7f11c6afdceec0213f00fb822e'
P='63f3254d8c2ef30febd244578ffc79e9b9eb99c007fd7984857da6a058c802bb'
B='a91d278387967f7dcf537a5658a8f7cfd0d158b97558f2bfb7f1e95f4364ccdd'
S='0c30d176e932e068a07903f3c47eff21d9aed66c34f48a511db5e34699305c54'
F28='1836c9307b51951fbe1e1bfb09cd562e0725f83f3d23910ad294c4b1b5a31377'
PFX='''//! Proof over an extracted, byte-identified historical instruction block, not an entire dispatcher.
#[path="wasm_countdown_derived.rs"] pub mod inferred;
use inferred::*;use inferred::wasm::*;use vstd::prelude::*;
verus! {
pub struct Fuel{pub fuel:u64}
pub struct Meter{pub limits:Fuel}
pub open spec fn low(x:Seq<u64>)->u32 recommends x.len()>0{x[0] as u32}
pub open spec fn initial(x:Seq<u64>)->u32 recommends x.len()==4{((low(x) as int)+(x[1] as int)) as u32}
pub open spec fn min3(a:nat,b:nat,c:nat)->nat{let m=if a<=b{a}else{b};if m<=c{m}else{c}}
pub open spec fn extra_of(x:Seq<u64>,f:u64)->nat recommends x.len()==4,low(x)>0u32{min3((low(x) as nat-1) as nat,63,(f as nat)/12)}
'''
SIG='''(rt:&mut Meter,x:&mut [u64],Ghost(s):Ghost<Store>)
    requires old(x)@.len()==4,low(old(x)@)>0u32,
        (low(old(x)@) as int)+(old(x)@[1] as int)<=0xffff_ffffint,
    ensures ({let a=old(x)@;let t=1+extra_of(a,old(rt).limits.fuel);
        final(x)@.len()==4 && final(x)@[0] as int==low(a) as int-t && final(x)@[1] as int==a[1] as int+t
        && final(x)@[2]==a[2] && final(x)@[3]==a[3] && final(rt).limits.fuel as int == old(rt).limits.fuel as int-12*(t-1)
        && eval_steps(decoded(),countdown_head(low(a),a[1] as u32,s),12*t)==
           Transition::Next(countdown_head(final(x)@[0] as u32,final(x)@[1] as u32,s))}),
'''
ENTRY='''let ghost ent=x@;let ghost f0=rt.limits.fuel;let ghost init=initial(ent);
proof{assert(inv(init,low(ent),ent[1] as u32));}
'''
AFTER_EXTRA='''proof{
    assert(extra as nat==extra_of(ent,f0));
    assert(0<=(extra as int)<(low(ent) as int));
    assert(extra<=63 && extra as int<=f0 as int/12);
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(f0 as int,12);
    assert((f0 as int)%12>=0);assert(12*(extra as int)<=f0 as int);
}'''
AFTER_FUEL='''proof{
    assert(rt.limits.fuel as int==f0 as int-12*(extra as int));
    assert(eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),0)==Transition::Next(countdown_head(low(ent),ent[1] as u32,s)));
}'''
INNER='''for _ in it: 0..=extra
    invariant ent==old(x)@,ent.len()==4,x@.len()==4,x@[2]==ent[2],x@[3]==ent[3],f0==old(rt).limits.fuel,
        init==initial(ent),low(ent)>0u32,extra as nat==extra_of(ent,f0),(extra as int)<(low(ent) as int),extra<=63,
        it.seq().len()==extra as int+1,0<=it.index()<=it.seq().len(),
        (x@[0] as u32) as int==low(ent) as int-it.index(),
        it.index()>0 ==> x@[0]<=u32::MAX as u64,
        x@[1] as int==ent[1] as int+it.index(),x@[1]<=u32::MAX as u64,
        inv(init,x@[0] as u32,x@[1] as u32),
        rt.limits.fuel as int==f0 as int-12*(extra as int),
        eval_steps(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*(it.index() as nat))==
            Transition::Next(countdown_head(x@[0] as u32,x@[1] as u32,s)),
    {'''
BEFORE_STORE='''let ghost r=x@[0] as u32;let ghost c=x@[1] as u32;let ghost j=it.index() as nat;
proof{
    assert(it.index()<=extra as int);assert(r>0u32);
    iteration(init,r,c,s);
    lemma_eval_concat(decoded(),countdown_head(low(ent),ent[1] as u32,s),12*j,12);
    assert(12*j+12==12*(j+1));
}'''
AFTER_STORE='''proof{
    assert(x@[0] as int==r as int-1);
    assert(x@[1] as int==c as int+1);
    assert(rank(x@[0] as u32)<rank(r));
}'''
def bind(plan,seg):
    q=re.fullmatch(rb'let extra=\(x\[(\d+)\] as u32 as u64\)\.wrapping_sub\(1\)\.min\(63\)\.min\(rt\.limits\.fuel/(\d+)\);\s*rt\.limits\.fuel-=extra\*(\d+);\s*for _ in 0\.\.=extra\{x\[(\d+)\]=\(x\[(\d+)\] as u32\)\.wrapping_add\((\d+)u64 as u32\) as u64;\s*x\[(\d+)\]=\(x\[(\d+)\] as u32\)\.wrapping_sub\((\d+)u64 as u32\) as u64;\s*\}',seg)
    req(q is not None,'unsupported ordinary loop/control/assignment shape')
    source,divisor,cost,cout,cin,step_c,rout,rin,step_r=map(int,q.groups())
    r,c=plan['rank_local'],plan['count_local']
    req(r!=c and source==rout==rin==r and cout==cin==c,'Wasm local/actual slot mismatch')
    req([-step_r,step_c]==plan['deltas'] and plan['invariant_weights']==[1,1],'Wasm/actual recurrence mismatch')
    req(divisor==cost==12,'unsupported fuel denominator/price')
    return r,c
def lifts(data,roles,canonical_witness=False):
    # Store actual input offsets for every proof-only insertion, not global string stripping.
    body=data.decode(); header='for _ in 0..=extra{'; req(body.count(header)==1 and body.endswith('}'),'unrecognized batched iterator')
    e=body.index(';')+1;charge=body.index(';',e)+1;loop=body.index(header)
    r,c=roles
    invariant=f'inv(init,x@[{r}] as u32,x@[{c}] as u32)'
    proof_inner=INNER.replace('inv(init,x@[0] as u32,x@[1] as u32)',invariant)
    if canonical_witness:
        proof_inner=proof_inner.replace('x@.len()==4,x@[2]','x@.len()==4,x@[0]<=u32::MAX as u64,x@[2]')
    segments=[('',ENTRY),(body[:e],body[:e]+AFTER_EXTRA),(body[e:charge],body[e:charge]+AFTER_FUEL),(body[charge:loop],body[charge:loop]),(header,proof_inner+BEFORE_STORE),(body[loop+len(header):-1],body[loop+len(header):-1]+AFTER_STORE),('}','}')]
    ann=''.join(v for _,v in segments);i=0;erased=''
    for old,new in segments:
        req(ann[i:i+len(new)]==new,'annotation span changed');erased+=old;i+=len(new)
    req(i==len(ann) and erased.encode()==data,'annotation span error')
    req(erase(ann,proof_inner).encode()==data,'non-erasing annotation');return ann
def erase(ann,proof_inner):
    # Independent inverse removes only literal ghost declarations / proof statements, never an
    # executable input span. The sole syntax change left is the verified iterator label/invariant.
    tmp=ann
    for ghost in (ENTRY,AFTER_EXTRA,AFTER_FUEL,BEFORE_STORE,AFTER_STORE):
        req(ghost.startswith(('proof{','let ghost ')) and tmp.count(ghost)==1,'missing/duplicate ghost text')
        tmp=tmp.replace(ghost,'',1)
    req(proof_inner.startswith('for _ in it: 0..=extra\n    invariant ') and proof_inner.count('{')==1 and tmp.count(proof_inner)==1,'invalid erased iterator contract')
    return tmp.replace(proof_inner,'for _ in 0..=extra{',1)
def generate(wat,part,tracked,local,model,f28,mut=False):
    req(H(wat)==I and H(part)==P,'unknown ordinary input or generated body')
    fingerprint=['input_wat_sha256','igata_binary_sha256','emitted_part_sha256','emitted_dispatch_body_sha256','erased_outer_annotation_sha256','erased_inner_annotation_sha256','native_runtime_source_sha256','native_tick_body_sha256','proved_native_tick_tail_sha256','ordinary_manifest_sha256','independent_semantics_sha256','verifier_version','results']
    req(all(k in local and local[k]==tracked.get(k) for k in fingerprint),'wrong historical provenance')
    plan,out=derive(wat,model,tracked);req(out==f28 and H(out)==F28,'stale derived source')
    req((plan['head'],plan['exit'],plan['rank_local'],plan['count_local'],plan['deltas'],plan['invariant_weights'],plan['iteration_steps'])==(2,14,0,1,[-1,1],[1,1],12),'unknown invariant/rank')
    req(H(part[113:739])==B and part.count(b'4=>{rt.tick(3)?;x[2]=(x[0] as u32==0) as u64;')==1 and part[303-12:303]==b'rt.tick(9)?;' and part[550:565]==b'pc=4;continue;\n','unknown admitted head/entry/backedge')
    seg=part[303:550];req(H(seg)==S,'wrong original executable fragment')
    roles=bind(plan,seg)
    if not mut:return (PFX+'pub fn verify_batch'+SIG+'{'+lifts(seg,roles)+'}\n} // verus!\n').encode()
    variants=[('incorrect_short_batch',b'.min(63)',b'.min(62)'),('incorrect_remaining_slot',b'wrapping_sub(1u64 as u32)',b'wrapping_sub(0u64 as u32)'),('incorrect_prepaid_charge',b'extra*12;',b'extra*11;')]
    text='#[path="wasm_countdown_batch_fragment.rs"] mod actual;\nuse actual::*;use actual::inferred::*;use actual::inferred::wasm::*;use vstd::prelude::*;\nverus! {\n'
    # Concrete checked counterexamples only. The genuine positive remains all admissible raw x[0].
    sig=SIG.replace('old(x)@.len()==4,low(old(x)@)>0u32,','old(x)@.len()==4,old(x)@[0]==64u64,old(x)@[1]==0u64,old(rt).limits.fuel==756u64,low(old(x)@)>0u32,')
    for name,old,new in variants:
        req(seg.count(old)==1,'mutation site not unique');test=seg.replace(old,new);text+='pub fn '+name+sig+'{'+lifts(test,roles,True)+'}\n'
    text+='''pub proof fn concrete_counterexample_is_admitted()
    ensures ({let a=seq![64u64,0u64,99u64,17u64]; a.len()==4 && low(a)==64u32 && a[1]==0u64
        && low(a) as int+a[1] as int<=0xffff_ffffint && extra_of(a,756u64)==63nat
        && 756int-12int*63int==0int && 756int-11int*63int==63int}),
    {assert(756int/12==63);}
'''
    return (text+'} // verus!\n').encode()

def controls(args):
    w,p,t,l,m,f=args
    def swap(b,old,new): req(b.count(old)==1,'bad control axis');return b.replace(old,new)
    cases={'stale-input':(w+b' ',p,t,l,m,f),'stale-part':(w,p+b' ',t,l,m,f),
        'wrong-slot':(w,swap(p,b'x[0]=(x[0] as u32)',b'x[1]=(x[0] as u32)'),t,l,m,f),
        'wrong-cost':(w,swap(p,b'rt.tick(9)?',b'rt.tick(8)?'),t,l,m,f),
        'wrong-head':(w,swap(p,b'4=>{rt.tick(3)',b'5=>{rt.tick(3)'),t,l,m,f),
        'extra-effect':(w,swap(p,b'}pc=4;continue;',b'}x[3]=0;pc=4;continue;'),t,l,m,f),
        'stale-model':(w,p,t,l,m+b' ',f),'stale-f28':(w,p,t,l,m,f+b' '),
        'stale-compiler':(w,p,t,{**l,'igata_binary_sha256':'0'*64},m,f),
        'mixed-proof-receipt':(w,p,{**t,'input_wat_sha256':'76e7d41e0e5dcdf3b93b679c6608ae7f6dae7b1e87e4d878fe55ab048a68d189'},l,m,f)}
    for label,items in cases.items():
        try: generate(*items)
        except ValueError: continue
        raise ValueError('control was accepted: '+label)
    # Exercise the typed source-to-slot recognizer independently of the outer immutable identity checks.
    part=p[303:550];q={'rank_local':0,'count_local':1,'deltas':[-1,1],'invariant_weights':[1,1]}
    alternatives={'wrong-counter-slot':(q,part.replace(b'x[0]=',b'x[3]=')),'wrong-actual-unit-step':(q,part.replace(b'wrapping_add(1u64',b'wrapping_add(2u64')),'different-fuel-price':(q,part.replace(b'extra*12',b'extra*11')),'swapped-source-roles':({**q,'rank_local':1,'count_local':0},part)}
    for label,(spec,body) in alternatives.items():
        try: bind(spec,body)
        except ValueError: continue
        raise ValueError('shape control was accepted: '+label)
    ann=lifts(part,(0,1))
    req(erase(ann,INNER).encode()==part,'positive erasure')
    req(erase(ann.replace('x[1]=(x[1]','x[3]=0;x[1]=(x[1]',1),INNER).encode()!=part,'unexpected executable erased')
    req(erase(ann.replace('extra*12;', 'extra*11;',1),INNER).encode()!=part,'wrong fuel erased')
    return list(cases)+list(alternatives)+['extra-executable-not-erased','price-mutation-not-erased']
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--wat',type=Path,required=True);ap.add_argument('--part',type=Path,required=True);ap.add_argument('--origin-receipt',type=Path,required=True);ap.add_argument('--source-dir',type=Path,default=Path(__file__).resolve().parent);ap.add_argument('--negative',action='store_true');ap.add_argument('--write',type=Path);a=ap.parse_args()
    d=a.source_dir;args=(a.wat.read_bytes(),a.part.read_bytes(),json.loads((d/'countdown_initial_evidence.json').read_text()),json.loads(a.origin_receipt.read_text()),(d/'wasm_semantics.rs').read_bytes(),(d/'wasm_countdown_derived.rs').read_bytes())
    b=generate(*args,mut=a.negative);ctl=controls(args)
    if a.write:
        with a.write.open('xb') as h:h.write(b)
    print(json.dumps({'overlay_sha256':H(b),'bytes':len(b),'rejected':ctl,'no_new_guest_generation':True}))
