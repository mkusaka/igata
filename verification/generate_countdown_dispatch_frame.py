#!/usr/bin/env python3
"""Proof-only: attach derived logical roles and exact metering/frame conditions to one historical dispatcher."""
from pathlib import Path
import argparse,ast,hashlib,json,re,sys
sys.dont_write_bytecode=True
from generate_countdown_batch_fragment import generate as fragment,req,H
from generate_countdown_loop_invariant import infer
FILES={'verify_chain.py':'733c18ae728829c4d055a9443f28589dcdfcac5c62dbe17ce17323bc76e1dcec','verify_control.py':'684cab1c2a45f4c006828906e35e001ddf32bce959dd975ab2948d3947c0bd22','verify_countdown.py':'5e7a1d7ddf879f9eb6d0cfb2b548e16d571f94aad4501c890aaf9e82a7c7704c','verify_countdown_failure.py':'8df49da6a138d8e0bfb7ea1f5e065460c13496980c6f2227b949c8de9ea62b1f','verify_countdown_failure_frame.py':'3bcd80b52f703cdf3643e5743a2520d212920ea044e3a667ad0ed5f57b911786'}
def templates(base,name,symbols,env=None):
    # Read only approved, immutable pure string templates and named transformations; never execute
    # any module-level runner/import or inspect any other guest / toolchain / proof metadata.
    src=(base/name).read_bytes();req(H(src)==FILES[name],'stale template: '+name)
    d=dict(env or {});s=set(symbols);nodes=[]
    for node in ast.parse(src).body:
        if isinstance(node,ast.Assign) and len(node.targets)==1 and isinstance(node.targets[0],ast.Name) and node.targets[0].id in s:nodes.append(node)
        if isinstance(node,ast.FunctionDef) and node.name in s:nodes.append(node)
    req(len(nodes)==len(s),'missing template subset');exec(compile(ast.Module(body=nodes,type_ignores=[]),name,'exec'),d);return d
def rep(s,old,new):
    req(s.count(old)==1,'marker not uniquely recognized: '+old[:50]);return s.replace(old,new,1)
def schedule(part):
    labels=[int(s) for s in re.findall(rb'(\d+)=>\{rt.tick\(',part)]
    costs=[int(s) for s in re.findall(rb'rt.tick\((\d+)\)\?;',part)]
    req(labels==[0,4,18,19] and costs==[4,3,9,1,1],'unrecognized deterministic checkpoint ordering')
    req(b'if WIDE{hi.copy_within(2..3,0);}' in part and b'if x.len()!=4{' in part,'wrong scratch/WIDE layout')
    return labels,costs
def construct(base,args,negative=False):
    wat,part,tr,local,model,f28=args
    req(H(Path(fragment.__code__.co_filename).read_bytes())=='c13a3dc1083b2b177e739ede2a5222a4c370455605c149373445994b83f953c7','unrecognized fragment generator')
    guard=fragment(*args);req(H(guard)=='415d553ea6408c641fca3b6e8c51f69f09da94c3bf96fce182d8115c5c37fad8','unrecognized actual-fragment proof')
    plan=infer(wat);labels,costs=schedule(part)
    head,exit,ret=labels[1:];c0,ch,cb,cl,cr=costs
    req(ch+cb==plan['iteration_steps']==12 and c0+ch+cl+cr==9,'unsupported derived cost/profile')
    env={'replace_once':rep};cont=templates(base,'verify_control.py',['RUNTIME_PREFIX'],env)
    d=templates(base,'verify_countdown.py',['SPEC','CONTRACT','ENTRY_GHOST','OUTER','EXTRA','BATCH_GHOST','INNER','ITER_GHOST','BRIDGE','annotate','overlay'],{**env,'RUNTIME_PREFIX':cont['RUNTIME_PREFIX']})
    fail=templates(base,'verify_countdown_failure.py',['FAILURE_SPEC','AT_HEAD','AT_BODY','AT_EXIT_18','AT_EXIT_19','OLD','NEW','INSERTIONS','strengthen'],env)
    frame=templates(base,'verify_countdown_failure_frame.py',['FRAME','HEAD_ORIGINAL','HEAD_NEW','EXIT18_ORIGINAL','EXIT18_NEW','EXIT19_ORIGINAL','EXIT19_NEW','INNER_ORIGINAL','INNER_NEW','PROGRESS','EXACT','CONTRACT','annotate'],{**env,'NEW':fail['NEW']})
    body=part[113:739].decode();start=part.index(b'pub fn f0(');signature=part[start:113].decode()
    # This implementation verifies the math model of a synchronous checkpoint. It is deliberately not a native tick body.
    tick='if self.limits.fuel<cost {return Err(Trap::FuelExhausted);} self.limits.fuel-=cost;Ok(())}'
    fixed=d['overlay'](signature,body,tick,'pub const WIDE:bool=false;')
    strong=frame['annotate'](fail['strengthen'](fixed))
    strong=rep(strong,'mod wasm_semantics;\nuse wasm_semantics::*;','#[path="wasm_countdown_derived.rs"] pub mod inferred;\nuse inferred::wasm::*;')
    strong=rep(strong,'out of scope; its deterministic fuel tail is copied verbatim.','out of scope; this synchronous fuel model is independently verified, not native code.')
    # New ghost fragments are inserted only into already ghost syntax or proof statements. Re-erase all
    # fresh annotations to the exact prior strengthening; it already re-erases to fixed and to body.
    baseline=strong
    r,c=plan['rank_local'],plan['count_local'];insert=[]
    anchor='    x@[1] as int == batch_count + batch_iter.index(),'
    insert.append((anchor,f'    inferred::inv(initial,x@[{r}] as u32,x@[{c}] as u32),\n'+anchor))
    anchor='    assert(x@[1] < u32::MAX as u64);'
    insert.append((anchor,anchor+f'\n    inferred::iteration(initial,x@[{r}] as u32,x@[{c}] as u32,model_store(rt));'))
    rank_anchor=f'    else if pc == {head} {{ (3 * (x@[{r}] as u32) as int + 3) as nat }}'
    insert.append((rank_anchor,f'    else if pc == {head} {{ 3 * inferred::rank(x@[{r}] as u32) + 3 }}'))
    bridge_pos=strong.index('pub fn verify_countdown(')
    prior=strong[:bridge_pos];bridge=strong[bridge_pos:]
    for old,new in insert: prior=rep(prior,old,new)
    undo=prior
    for old,new in reversed(insert):undo=rep(undo,new,old)
    req(undo+bridge==baseline,'WAT-invariant ghost erasure failed')
    bridge_spec='''        result == Ok(Step::Return) ==>
            wasm_countdown(raw_slot_i32(old(x)@[0])) == Some(final(x)@[0] as u32),'''
    strengthened=bridge_spec+'''
        result == Ok(Step::Return) ==> eval_steps(inferred::decoded(),countdown_initial(old(x)@[0] as u32,model_store(old(rt))),12*((old(x)@[0] as u32) as nat)+7)==Transition::Return(seq![Value::I32(final(x)@[0] as u32)],model_store(final(rt))),
        result == Err(Trap::FuelExhausted) && old(rt).limits.fuel>=4u64 ==>
            eval_steps(inferred::decoded(),countdown_head(old(x)@[0] as u32,0u32,model_store(old(rt))),
                12*(available_iterations(old(x)@[0] as u32,old(rt).limits.fuel) as nat))==
                Transition::Next(countdown_head(final(x)@[0] as u32,final(x)@[1] as u32,model_store(final(rt)))),
'''
    bridge=rep(bridge,bridge_spec,strengthened)
    bridge=rep(bridge,'    let ghost raw = x@[0];','    let ghost raw = x@[0];let ghost n=raw as u32;let ghost f=rt.limits.fuel;let ghost s=model_store(rt);\n    proof {inferred::finish(n,s);if f>=4u64{let k=available_iterations(n,f);assert(0<=k<=n as int);inferred::prefix(n,k as nat,s);}}')
    out=prior+bridge
    if not negative:return out.encode()
    return NEGATIVE.encode()
NEGATIVE='''#[path="wasm_countdown_dispatch_frame.rs"] mod verified;
use verified::*;use vstd::prelude::*;
verus! {
pub fn incorrect_early_fuel(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64])
    requires old(x)@==seq![2u64,99u64,17u64,48u64],old(rt).limits.fuel==8u64,
    ensures final(rt).limits.fuel==4u64,
{let _=verify_countdown(rt,x,hi,0);}
pub fn incorrect_early_high_half(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64])
    requires old(x)@==seq![4294967297u64,9u64,17u64,8u64],old(rt).limits.fuel==4u64,
    ensures final(x)@[0]==1u64,
{let _=verify_countdown(rt,x,hi,0);}
pub fn incorrect_exit_slot(rt:&mut Runtime,x:&mut[u64],hi:&mut[u64])
    requires old(x)@==seq![0u64,9u64,17u64,8u64],old(rt).limits.fuel==7u64,
    ensures final(x)@[2]==0u64,
{let _=verify_countdown(rt,x,hi,0);}
} // verus!
'''

def controls(part):
    axes=[('wrong-entry-tick',b'rt.tick(4)?;',b'rt.tick(3)?;'),('wrong-head-tick',b'rt.tick(3)?;',b'rt.tick(2)?;'),('wrong-body-tick',b'rt.tick(9)?;',b'rt.tick(8)?;'),('swapped-exit-label',b'18=>{',b'19=>{'),('late-charge',b'18=>{rt.tick(1)?;x[2]=x[1];',b'18=>{x[2]=x[1];rt.tick(1)?;'),('wide-slot-unknown',b'if WIDE{',b'if true{'),('wrong-slot-count',b'if x.len()!=4',b'if x.len()!=5')]
    for label,a,b in axes:
        req(part.count(a)==1,'invalid shape control')
        try:schedule(part.replace(a,b))
        except ValueError:continue
        raise ValueError('accepted wrong checkpoint schedule: '+label)
    return [n for n,_,_ in axes]
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--wat',type=Path,required=True);ap.add_argument('--part',type=Path,required=True);ap.add_argument('--origin-receipt',type=Path,required=True);ap.add_argument('--source-dir',type=Path,default=Path(__file__).resolve().parent);ap.add_argument('--negative',action='store_true');ap.add_argument('--write',type=Path);a=ap.parse_args()
    d=a.source_dir;args=a.wat.read_bytes(),a.part.read_bytes(),json.loads((d/'countdown_initial_evidence.json').read_text()),json.loads(a.origin_receipt.read_text()),(d/'wasm_semantics.rs').read_bytes(),(d/'wasm_countdown_derived.rs').read_bytes()
    b=construct(d,args,a.negative);cs=controls(args[1])
    if a.write:
        with a.write.open('xb') as h:h.write(b)
    print(json.dumps({'proof_source_sha256':H(b),'bytes':len(b),'schedule_rejections':cs,'no_guest_generation':True}))
