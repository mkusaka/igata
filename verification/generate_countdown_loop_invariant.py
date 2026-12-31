#!/usr/bin/env python3
"""Derive an affine invariant for one source-identified, typed WebAssembly natural loop."""
from __future__ import annotations
import argparse,ast,hashlib,json,math,re
from pathlib import Path
HERE=Path(__file__).resolve().parent
WAT_SHA='3a11c60176a2f0d3553f58635099a5f5b75aef7f11c6afdceec0213f00fb822e'
HOST_SHA='5e7a1d7ddf879f9eb6d0cfb2b548e16d571f94aad4501c890aaf9e82a7c7704c'
MODEL_SHA='2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076'
def h(b):return hashlib.sha256(b).hexdigest()
def need(ok,why):
    if not ok:raise ValueError(why)
def input_wat(src):
    b=src.read_bytes();need(h(b)==HOST_SHA,'unrecognized source-host fixture')
    values=[ast.literal_eval(n.value) for n in ast.parse(b).body if isinstance(n,ast.Assign) and len(n.targets)==1 and getattr(n.targets[0],'id',None)=='WAT']
    need(len(values)==1 and type(values[0]) is bytes,'ambiguous fixture');return values[0]
def readop(tokens):
    groups=[];edges=[];ops=[];ip=0;controls=[]
    while ip<len(tokens):
        op=tokens[ip];ip+=1
        if op in ('block','loop'):
            frame={'kind':op,'start':len(ops),'fix':[]};groups.append(frame);controls.append(frame);continue
        if op=='end':
            need(groups,'unexpected end');g=groups.pop();g['end']=len(ops)
            for i in g['fix']:ops[i][1]=len(ops)
            continue
        if op in ('local.get','local.set','i32.const','br_if','br'):
            need(ip<len(tokens) and re.fullmatch(r'[0-9]+',tokens[ip]),'unsigned immediate required')
            n=int(tokens[ip]);ip+=1
            if op.startswith('br'):
                need(n<len(groups),'unknown branch level');dest=groups[-1-n];i=len(ops)
                edges.append((i,op,n,dest['kind']));ops.append([op,dest['start'] if dest['kind']=='loop' else None])
                if dest['kind']=='block':dest['fix'].append(i)
            else:
                need(n<=(2**32-1) if op=='i32.const' else n<2,'wrong local/constant');ops.append([op,n])
        else:
            need(op in ('i32.add','i32.sub','i32.eqz'),'unknown instruction');ops.append([op])
    need(not groups and len(controls)==2 and [g['kind'] for g in controls]==['block','loop'],'unsupported control form')
    return ops,edges,controls
def affine(body):
    locals_=[(1,0,0),(0,1,0)];stack=[];writes=[]
    for op,*args in body:
        if op=='local.get':stack.append(locals_[args[0]])
        elif op=='i32.const':stack.append((0,0,args[0]))
        elif op in ('i32.add','i32.sub'):
            need(len(stack)>=2,'underflow');rhs=stack.pop();lhs=stack.pop();s=1 if op=='i32.add' else -1
            stack.append(tuple(a+s*b for a,b in zip(lhs,rhs)))
        elif op=='local.set':
            need(stack,'set underflow');locals_[args[0]]=stack.pop();writes.append(args[0])
        else:raise ValueError('unsupported effect in affine body')
    need(not stack and len(writes)==2 and set(writes)=={0,1},'not two distinct local updates');return locals_
def infer(wat):
    # Narrow module/type envelope. Parse the body independently rather than trusting a user-provided rank, CFG or invariant.
    m=re.fullmatch(rb'\(module \(func \(export "loop"\) \(param i32\) \(result i32\) \(local i32\) ([a-z.0-9_ ]+)\)\)\n',wat)
    need(m,'unsupported module, locals, types or grammar');ops,edges,gs=readop(m[1].decode().split());outer,loop=gs
    head=loop['start'];end=outer['end'];need(outer['start']==head and loop['end']==end,'nested entry mismatch')
    need(len(edges)==2 and edges[0][1:]==('br_if',1,'block') and edges[1][1:]==('br',0,'loop'),'unsupported entry/exit/branches')
    guard,back=edges[0][0],edges[1][0]
    need(guard==head+2 and back+1==end and ops[head][0]=='local.get' and ops[head+1]==['i32.eqz'] and ops[guard][1]==end and ops[back][1]==head,'guard or backedge mismatch')
    rank=ops[head][1];other=1-rank
    need(ops[:head]==[['i32.const',0],['local.set',other]] and ops[end:]==[['local.get',other]],'unrecognized init/output')
    env=affine(ops[guard+1:back]);need([v[:2] for v in env]==[(1,0),(0,1)],'not constant affine shifts')
    dec=-env[rank][2];inc=env[other][2];need(dec>0 and inc>0,'no decreasing rank')
    g=math.gcd(inc,dec);weights=[inc//g,dec//g]
    # Existing independent interpreter lemma supports this exact unit-step, param-0 profile.
    need(rank==0 and dec==inc==1 and weights==[1,1],'unsupported bridge recurrence')
    return dict(ops=ops+[['end']],head=head,exit=end,guard=guard,backedge=back,rank_local=rank,count_local=other,
                deltas=[env[rank][2],env[other][2]],invariant_weights=weights,iteration_steps=back-head+1,
                fixed_steps=head+(guard-head+1)+(len(ops)+1-end))
def rust_op(o):
    op,*a=o
    if op in ('br','br_if'):
        return 'Instr::'+('Br' if op=='br' else 'BrIf')+'(Label{target:'+str(a[0])+',base:0,types:Seq::empty()})'
    name={'local.get':'LocalGet','local.set':'LocalSet','i32.const':'I32Const','i32.add':'I32Add','i32.sub':'I32Sub','i32.eqz':'I32Eqz','end':'End'}[op]
    return 'Instr::'+name+('('+str(a[0])+('u32' if op=='i32.const' else '')+')' if a else '')
def render(p):
    template="//! Generated proof of an induction invariant inferred from the accepted countdown WAT. No emitted guest is reconstructed.\n#[path=\"wasm_semantics.rs\"] pub mod wasm;\nuse wasm::*;use vstd::prelude::*;\nverus! {\npub open spec fn decoded()->Function {\n    Function{local_types:seq![ValueType::I32,ValueType::I32],results:seq![ValueType::I32],code:seq![\n@OPS@\n    ]}\n}\npub open spec fn inv(initial:u32,r:u32,c:u32)->bool { @CR@*(r as int) + @CC@*(c as int)==initial as int }\npub open spec fn rank(r:u32)->nat {r as nat}\npub proof fn identified()\n    ensures decoded()==countdown_function(),\n{assert(decoded().code =~= countdown_function().code);}\npub proof fn iteration(initial:u32,r:u32,c:u32,store:Store)\n    requires inv(initial,r,c),r>0u32,\n    ensures c<0xffff_ffffu32,inv(initial,((r as int)-@DEC@) as u32,((c as int)+@INC@) as u32),\n       rank(((r as int)-@DEC@) as u32)<rank(r),\n       eval_steps(decoded(),countdown_head(r,c,store),@CYCLE@)==Transition::Next(\n         countdown_head(((r as int)-@DEC@) as u32,((c as int)+@INC@) as u32,store)),\n{identified();lemma_countdown_iteration(r,c,store);}\npub proof fn prefix(initial:u32,k:nat,store:Store)\n    requires k<=initial as nat,\n    ensures eval_steps(decoded(),countdown_head(initial,0u32,store),@CYCLE@*k)==\n        Transition::Next(countdown_head(((initial as int)-k) as u32,k as u32,store)),\n    decreases k,\n{\n    if k==0 {assert(eval_steps(decoded(),countdown_head(initial,0u32,store),0)==Transition::Next(countdown_head(initial,0u32,store)));}\n    else {\n        let j=(k-1) as nat;prefix(initial,j,store);let r=((initial as int)-j) as u32;let c=j as u32;\n        assert(inv(initial,r,c));iteration(initial,r,c,store);\n        lemma_eval_concat(decoded(),countdown_head(initial,0u32,store),@CYCLE@*j,@CYCLE@);\n        assert(@CYCLE@*j+@CYCLE@==@CYCLE@*k);\n    }\n}\n// A verification-only executable reference loop with generated invariant, variant and proof call; not the historical Rust dispatcher.\npub fn induction_loop(input:u32)->(result:u32)\n    ensures result==input,\n{\n    let mut r=input;let mut c=0u32;\n    let ghost store=Store{memories:Seq::empty(),globals:Seq::empty()};\n    while r!=0u32\n        invariant inv(input,r,c),\n        decreases rank(r),\n    {\n        proof{iteration(input,r,c,store);}\n        c+=@INC@u32;r-=@DEC@u32;\n    }\n    c\n}\npub proof fn finish(initial:u32,store:Store)\n    ensures eval_steps(decoded(),countdown_initial(initial,store),@CYCLE@*(initial as nat)+@FIXED@)==\n        Transition::Return(seq![Value::I32(initial)],store),\n{identified();lemma_countdown_transition(initial,store);}\npub proof fn distinctions(store:Store)\n    ensures !inv(3u32,2u32,0u32),!(rank(2u32)>rank(3u32)),\n      eval_steps(decoded(),countdown_head(3u32,0u32,store),@CYCLE@)==Transition::Next(countdown_head(2u32,1u32,store)),\n      eval_steps(decoded(),countdown_initial(3u32,store),@CYCLE@*3+@FIXED@)==Transition::Return(seq![Value::I32(3u32)],store),\n{prefix(3u32,1,store);finish(3u32,store);}\n} // verus!\n"
    fields={'@OPS@':',\n'.join('        '+rust_op(o) for o in p['ops']), '@CR@':p['invariant_weights'][0], '@CC@':p['invariant_weights'][1],
            '@DEC@':-p['deltas'][0], '@INC@':p['deltas'][1], '@CYCLE@':p['iteration_steps'], '@FIXED@':p['fixed_steps']}
    for k,v in fields.items():need(k in template,'missing proof insertion');template=template.replace(k,str(v))
    return template.encode()
def derive(w,model,receipt):
    need(h(w)==WAT_SHA,'unrecognized WAT identity');need(h(model)==MODEL_SHA,'independent source changed')
    need(receipt.get('input_wat_sha256')==WAT_SHA and h(json.dumps(receipt,sort_keys=True,separators=(',',':')).encode())=='1c9f341cfb0b6106ea9ec94f4c18f2487cc243884bfc7db95c35c143ab334bbd','wrong prior fixture')
    p=infer(w);return p,render(p)
def controls(w,model,receipt):
    def swap(old,new):
        need(old in w,'missing control anchor');return w.replace(old,new,1)
    candidates=[
        ('wrong-input-width',lambda:infer(swap(b'(param i32)',b'(param i64)'))),
        ('counter-skips-two',lambda:infer(swap(b'i32.const 1 i32.add',b'i32.const 2 i32.add'))),
        ('rank-does-not-decrease',lambda:infer(swap(b'i32.const 1 i32.sub',b'i32.const 1 i32.add'))),
        ('unexpected-read',lambda:infer(swap(b'local.get 1 i32.const 1',b'local.get 0 i32.const 1'))),
        ('wrong-exit-label',lambda:infer(swap(b'br_if 1',b'br_if 0'))),
        ('wrong-backedge',lambda:infer(swap(b'br 0 end',b'br 1 end'))),
        ('effect-in-loop',lambda:infer(swap(b'i32.add local.set 1',b'i32.add global.set 1'))),
        ('extra-operation',lambda:infer(swap(b'i32.eqz br_if',b'i32.eqz nop br_if'))),
        ('bad-stack',lambda:infer(swap(b'local.get 1 i32.const 1 i32.add',b'i32.const 1 i32.add'))),
        ('nonzero-initial-count',lambda:infer(swap(b'i32.const 0 local.set 1',b'i32.const 1 local.set 1'))),
        ('unrecognized-wat-identity',lambda:derive(w+b' ',model,receipt)),
        ('unrecognized-interpreter',lambda:derive(w,model+b' ',receipt)),
        ('wrong-prior-fixture',lambda:derive(w,model,{})),
    ]
    names=[]
    for name,f in candidates:
        try:f()
        except ValueError:names.append(name)
        else:raise ValueError('incorrect acceptance: '+name)
    return names
if __name__=='__main__':
    cli=argparse.ArgumentParser(description=__doc__);cli.add_argument('--write',type=Path,help='create a new proof file only');cli.add_argument('--source-dir',type=Path,default=HERE);a=cli.parse_args()
    w=input_wat(a.source_dir/'verify_countdown.py');model=(a.source_dir/'wasm_semantics.rs').read_bytes()
    receipt=json.loads((a.source_dir/'countdown_initial_evidence.json').read_text());p,out=derive(w,model,receipt);bad=controls(w,model,receipt)
    if a.write:
        with a.write.open('xb') as f:f.write(out)
    else:need(out==(HERE/'wasm_countdown_derived.rs').read_bytes(),'stale generated proof')
    print(json.dumps({'plan':p,'rejections':bad,'overlay_sha256':h(out)},sort_keys=True))
