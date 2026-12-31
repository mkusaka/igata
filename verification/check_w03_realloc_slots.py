#!/usr/bin/env python3
"""Check the historical f3/f8 byte intervals and derive the source-program encoding from pinned WAT."""
import argparse
import hashlib
import re
from pathlib import Path
from check_w03_discriminant import check as historical

HERE=Path(__file__).resolve().parent
RAW='68d1c3bebafcfd2e7607cb36acd90e3ec728e459d4cecc783cb0c54d8f2bfb2a'
PART='ea6c80c41129a7ee749ba25d982a0610bbbb69cb040a713614a00d24790f2414'
WAT='f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da'
MODEL='2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076'
MUTANTS=[
    ('incorrect_alignment_operand',b'(x[2] as u32).wrapping_sub(1u64',b'(x[3] as u32).wrapping_sub(1u64'),
    ('incorrect_mask_union',b'as u64&(0u64',b'as u64|(0u64'),
    ('incorrect_next_slot',b'x[5]=(x[4]',b'x[4]=(x[4]'),
]
def sha(x):return hashlib.sha256(x).hexdigest()
def need(x,msg):
    if not x:raise ValueError(msg)
def section(s,start,end):
    need(s.count(start)==1 and s.count(end)==1,'section not unique')
    return s.split(start,1)[1].split(end,1)[0]
def function(s,prefix):
    need(s.count(prefix)==1,'function not unique');b=s[s.index(prefix):];return b[:b.index(b'\n}\n')+3]
def opcodes(w):
    decl=b'(func (export "realloc") (param i32 i32 i32 i32) (result i32) (local $p i32)'
    block=w.split(decl,1)[1];need(w.count(decl)==1,'unknown four parameters + local')
    raw=block.split(b'global.get $next ',1)[1].split(b' global.set $next',1)[0]
    t=iter(raw.split());out=[]
    for tok in t:
        if tok==b'local.get':
            v=next(t);need(v in (b'2',b'3'),'unsupported local');out.append('Instr::LocalGet('+v.decode()+')')
        elif tok==b'i32.const':
            v=next(t);need(v in (b'0',b'1'),'unsupported const');out.append('Instr::I32Const('+v.decode()+')')
        elif tok==b'local.tee':
            need(next(t)==b'$p','unexpected tee');out.append('Instr::ExtraControl(ExtraControlOp::LocalTee(4))')
        else:
            m={b'i32.add':'I32Add',b'i32.sub':'I32Sub',b'i32.and':'I32And'}
            need(tok in m,'unsupported opcode');out.append('Instr::'+m[tok])
    return out
def check(wat, guest=None, receipt=None):
    historical(guest,receipt)
    w=wat.read_bytes();need(sha(w)==WAT and sha((HERE/'wasm_semantics.rs').read_bytes())==MODEL,'unknown WAT or independent source evaluator')
    pos=(HERE/'w03_realloc_slots.rs').read_bytes();neg=(HERE/'w03_realloc_slots_negative.rs').read_bytes()
    ops=opcodes(w);encoded=section(pos,b'Function{code:seq![',b'],\n      local_types:')
    need(len(ops)==11 and encoded==','.join(ops).encode(),'incorrect source op sequence')
    f=function(pos,b'pub fn emitted(');start=b'// BEGIN EXACT 213 BYTES\n';end=b'// END EXACT 213 BYTES\n'
    raw=section(f,start,end);need(len(raw)==213 and sha(raw)==RAW,'changed executable slice')
    witness=(HERE/'w03_realloc_slots_witness.rs').read_bytes()
    control=function(witness,b'pub fn control(').replace(b'pub fn control(',b'pub fn emitted(',1)
    general=b'    requires old(x)@.len()>5,\n'
    concrete=general+b'      old(x)@[2]==4u64,old(x)@[3]==9u64,old(x)@[5]==256u64,\n'
    ghost_bounds=b'    proof {\n        let mask=0u32.wrapping_sub(x[2] as u32);\n        ranges((x[5] as u32).wrapping_add((x[2] as u32).wrapping_sub(1)),mask);\n        ranges((x[5] as u32).wrapping_add((x[3] as u32).wrapping_sub(1)),mask);\n    }\n'
    need(control==f.replace(general,concrete,1).replace(start,ghost_bounds+start,1),'positive witness differs beyond common input values/proved range hints')
    f=control
    for i,(name,a,b) in enumerate(MUTANTS):
        mf=function(neg,b'fn '+name.encode()+b'(').replace(b'fn '+name.encode()+b'(',b'pub fn emitted(',1)
        mf=mf.replace(f'// BEGIN MUTANT {i}\n'.encode(),start,1).replace(f'// END MUTANT {i}\n'.encode(),end,1)
        need(raw.count(a)==1 and mf==f.replace(start+raw+end,start+raw.replace(a,b,1)+end,1),'mutation or contract differs: '+name)
    if guest:
        part=(guest/'src/part0.rs').read_bytes();need(sha(part)==PART,'changed generated dispatch part')
        need([m.start() for m in re.finditer(re.escape(raw),part)]==[632,2916],'unexpected actual occurrences')
        for k,p in [(3,632),(8,2916)]:
            need(re.findall(rb'pub fn f([0-9]+)\(',part[:p])[-1]==str(k).encode(),'occurrence belongs to wrong function')
    return {'verified_ordinary_historical_tree':guest is not None,'exact_byte_count':len(raw),'opcodes':ops,'mutants':len(MUTANTS)}
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--guest',type=Path);p.add_argument('--receipt',type=Path)
    p.add_argument('--wat',type=Path,default=HERE.parent/'tests/guests/preview2-env-children.wat')
    a=p.parse_args();print(check(a.wat,a.guest,a.receipt))
