#!/usr/bin/env python3
"""Check the exact original fill WAT and its independent normalized model; never builds or runs a guest."""
from pathlib import Path
import argparse,hashlib,re
HERE=Path(__file__).resolve().parent
SOURCE='f46f0a45f2ee3967e194b7131fd398635529e789b3f82c0cad756f1035416a2b'
FRAGMENT='757f01e7f7e1d8d39c2da11fc1c373605034c0aaddc994ceb1ff409e797ec689'
def h(b):return hashlib.sha256(b).hexdigest()
def need(ok,msg):
    if not ok:raise ValueError(msg)
def translate(body):
    m=re.fullmatch(r'\(func \(export "fill"\) ((?:\(param \$[a-z]+ i32\) ){4})\(result i32\)\s+loop (\$[a-z]+)\s+(.*?)\s+end local.get (\$[a-z]+)\)',body,re.S)
    need(m,'unexpected type or control shape');ids=re.findall(r'\(param (\$[a-z]+) i32\)',m[1]);need(len(set(ids))==4,'ambiguous locals')
    t=m[3].split();code=[];i=0
    while i<len(t):
        op=t[i];i+=1
        if op in ('local.get','local.set','local.tee','i32.const','br_if'):
            need(i<len(t),'missing immediate');v=t[i];i+=1
            if op.startswith('local.'):
                need(v in ids,'unknown local');v=ids.index(v);code.append(({'local.get':'Instr::LocalGet(','local.set':'Instr::LocalSet(','local.tee':'Instr::ExtraControl(ExtraControlOp::LocalTee('}[op])+str(v)+('))' if op=='local.tee' else ')'))
            elif op=='i32.const':
                need(v=='1','unknown stride');code.append('Instr::I32Const(1)')
            else:need(v==m[2] and i==len(t),'wrong backedge');code.append('Instr::BrIf(lab())')
        else:
            need(op in ('i32.add','i32.sub','i32.store8'),'unsupported opcode');code.append({'i32.add':'Instr::I32Add','i32.sub':'Instr::I32Sub','i32.store8':'Instr::IntegerStore(IntegerStoreKind::I32Store8,arg())'}[op])
    need(m[4] in ids,'invalid result local');code.extend(['Instr::LocalGet('+str(ids.index(m[4]))+')','Instr::End']);return ','.join(code)
def check(wat,proof):
    raw=wat.read_bytes();src=proof.read_text();need(h(raw)==SOURCE and h(raw[399:700])==FRAGMENT,'unrecognized WAT');body=raw[399:700].decode()
    normalized=translate(body);part=src.split('pub open spec fn f()->Function',1)[1].split('pub open spec fn fr(',1)[0]
    compact=lambda s:re.sub(r'\s+','',s)
    need(compact(part).split('code:seq![',1)[1].split(']}}',1)[0]==normalized,'decoded instructions do not match proof')
    need('MemArg{memory:0,offset:0,address_type:ValueType::I32}' in compact(src) and 'Label{target:0,base:0,types:Seq::empty()}' in compact(src),'wrong memory or label')
    controls=[]
    for name,a,b in [('wrong-width','i32.store8','i32.store'),('swapped-index','local.get $d local.get $byte','local.get $byte local.get $d'),('wrong-stride','i32.const 1 i32.add','i32.const 2 i32.add'),('wrong-branch','br_if $again','br_if $other'),('pretested','loop $again','block $again'),('wrong-branch-condition','local.tee $n br_if','local.set $n br_if')]:
        need(a in body,'missing mutation anchor')
        try:need(translate(body.replace(a,b,1))==normalized,'different normalized instruction stream')
        except ValueError:controls.append(name)
        else:raise ValueError('incorrect acceptance: '+name)
    return {'source':SOURCE,'fill_span':[399,700],'fill_sha256':FRAGMENT,'decoded_instructions':14,'branch_target':0,'exit':12,'rejected_controls':controls}
if __name__=='__main__':
    a=argparse.ArgumentParser();a.add_argument('--wat',type=Path,default=HERE.parent/'tests/fixtures/contiguous.wat');args=a.parse_args()
    print(check(args.wat,HERE/'wasm_contiguous_fill.rs'))
