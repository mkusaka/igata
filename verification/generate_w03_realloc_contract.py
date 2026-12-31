#!/usr/bin/env python3
"""Derive a historical two-write contract from a typed WAT stack slice and typed emitted expressions."""
import argparse
import hashlib
import json
import re
from pathlib import Path
import check_w03_realloc_slots as historical
HERE=Path(__file__).resolve().parent
ROOT=HERE.parent
PROOF='3e06df93676e3d6b9bf93508e43e4f496746bdfaa9a76e1ae9e10d84b3b617c2'
ORIGIN='4243ffcd5a58f63d6bb0ca773d5631d616614f877af3a3200e50e70f06b611de'
MAPPING={'top':5,'arg2':2,'arg3':3}
TOK=re.compile(r'\s+|wrapping_add|wrapping_sub|as\b|u32\b|u64\b|[0-9]+u64\b|[0-9]+|x\b|[][().=&;]')
def need(b,msg):
    if not b:raise ValueError(msg)
def sha(b):return hashlib.sha256(b).hexdigest()
def identity(role,observed,expected):need(observed==expected,'unsupported '+role+' identity')
def source_ops(ops):
    st=[('var','top')];saved=None
    for o in ops:
        if o in ('Instr::LocalGet(2)','Instr::LocalGet(3)'):st.append(('var','arg'+o[-2]))
        elif o in ('Instr::I32Const(0)','Instr::I32Const(1)'):st.append(('const',int(o[-2])))
        elif o in ('Instr::I32Add','Instr::I32Sub','Instr::I32And'):
            need(len(st)>=2,'source stack underflow');b=st.pop();a=st.pop();st.append((o[10:].lower(),a,b))
        elif o=='Instr::ExtraControl(ExtraControlOp::LocalTee(4))':
            need(st and saved is None,'unsupported tee or stack');saved=st[-1]
        else:raise ValueError('unsupported typed opcode')
    need(saved is not None and len(st)==1,'expected one tee and one stack result')
    return saved,st[0]
class Rust:
    def __init__(self,raw):
        s=raw.decode('ascii');ts=TOK.findall(s);need(''.join(ts)==s,'unrecognized emitted token')
        self.t=[a for a in ts if not a.isspace()];self.i=0;self.env={};self.reads=[];self.writes=[]
    def peek(self):return self.t[self.i] if self.i<len(self.t) else None
    def take(self,s=None):
        a=self.peek();need(a is not None and (s is None or a==s),'unexpected token: '+str(a));self.i+=1;return a
    def index(self):
        self.take('x');self.take('[');k=self.take();need(k.isdecimal(),'nonliteral slot');self.take(']');return int(k)
    def atom(self):
        t=self.peek()
        if t=='(':
            self.take();v=self.expr();self.take(')');return v
        if t=='x':
            i=self.index();self.reads.append(i);return self.env.get(i,('input',i))
        if t and t.endswith('u64') and t[:-3].isdecimal():
            self.take();val=int(t[:-3]);need(val<=0xffff_ffff,'unsupported wide constant');return ('wideconst',val)
        raise ValueError('unsupported atom')
    def term(self):
        x=self.atom()
        while self.peek() in ('as','.'):
            if self.peek()=='as':
                self.take();typ=self.take();need(typ in ('u32','u64'),'unknown integer width')
                if typ=='u32':
                    if x[0]=='input':x=('word',('slot',x[1]))
                    elif x[0]=='wideconst':x=('word',('const',x[1]))
                    elif x[0]=='zero':x=('word',x[1])
                    else:need(x[0]=='word','not a modeled narrowing')
                elif x[0]=='word':x=('zero',x[1])
                else:need(x[0] in ('input','wideconst','zero'),'not a u64')
            else:
                self.take();op=self.take();need(op in ('wrapping_add','wrapping_sub'),'unsupported method')
                self.take('(');y=self.expr();self.take(')')
                need(x[0]==y[0]=='word','wrapping arithmetic must be u32')
                x=('word',(op[9:],x[1],y[1]))
        return x
    def expr(self):
        x=self.term()
        while self.peek()=='&':
            self.take();y=self.term();need(x[0]==y[0]=='zero','mask requires zero-extended words')
            x=('zero',('and',x[1],y[1]))
        return x
    def parse(self):
        while self.peek() is not None:
            i=self.index();self.take('=');v=self.expr();self.take(';')
            need(v[0]=='zero' and i not in self.env,'non-extended or duplicate write');self.env[i]=v;self.writes.append((i,v[1]))
        need(len(self.writes)==2 and self.reads,'expected two distinct assignments');return self
def unify(a,b,bindings):
    if a[0]=='var':
        need(b[0]=='slot','non-input role');v=bindings.setdefault(a[1],b[1]);need(v==b[1],'inconsistent role')
    elif a[0]=='const':need(a==b,'constant mismatch')
    else:
        need(len(a)==len(b)==3 and a[0]==b[0],'operation/operand order mismatch')
        unify(a[1],b[1],bindings);unify(a[2],b[2],bindings)
def plan(ops,raw,insist_bytes=True):
    src=source_ops(ops);r=Rust(raw).parse();bindings={}
    for s,(dst,t) in zip(src,r.writes):unify(s,t,bindings)
    need(bindings==MAPPING and [w[0] for w in r.writes]==[4,5],'unrecognized input/output correspondence')
    if insist_bytes:need(sha(raw)==historical.RAW,'unrecognized historical spelling or statement')
    return {'source_ops':ops,'source_terms':src,'entry_roles':bindings,'writes':[w[0] for w in r.writes],
      'minimum_slots':1+max(r.reads+[w[0] for w in r.writes]),'emitted_block_sha256':sha(raw)}
def expr(t,bind):
    if t[0]=='var':return 'before['+str(bind[t[1]])+'] as u32'
    if t[0]=='const':return str(t[1])+'u32'
    need(t[0] in ('add','sub','and'),'unknown source word operation')
    return 'reference::wasm::i32_'+t[0]+'('+expr(t[1],bind)+','+expr(t[2],bind)+')'
def render(p,raw):
    b=p['entry_roles'];i,j=p['writes'];n=p['minimum_slots'];x,y=[expr(t,b) for t in p['source_terms']]
    head=f"""//! Generated from a checked WAT slice and two emitted slot assignments. Do not hand-edit.
#[path="w03_realloc_slots.rs"] pub mod reference;
use vstd::prelude::*;
use reference::wasm::{{Value,Store,Transition,eval_steps}};
verus! {{
pub open spec fn contract(before:Seq<u64>,after:Seq<u64>)->bool {{
    before.len()>={n} && after==before.update({i},({x}) as u64).update({j},({y}) as u64)
}}
pub fn run(x:&mut [u64])
    requires old(x)@.len()>={n},
    ensures contract(old(x)@,final(x)@),
{{
    proof {{
       reference::arithmetic(x[{b['top']}] as u32,x[{b['arg2']}] as u32,x[{b['arg3']}] as u32);
       reference::mask32((x[{b['top']}] as u32).wrapping_add((x[{b['arg2']}] as u32).wrapping_sub(1)),0u32.wrapping_sub(x[{b['arg2']}] as u32));
    }}
// BEGIN EXACT EMISSION
"""
    tail=f"""// END EXACT EMISSION
}}
pub proof fn source(before:Seq<u64>,after:Seq<u64>,loc:Seq<Value>,store:Store)
    requires contract(before,after),loc.len()==5,loc[2]==Value::I32(before[{b['arg2']}] as u32),loc[3]==Value::I32(before[{b['arg3']}] as u32),
    ensures eval_steps(reference::program(),reference::entry(loc,store,before[{b['top']}] as u32),{len(p['source_ops'])})==
      Transition::Next(reference::exit(loc,store,after[{i}] as u32,after[{j}] as u32)),
      after.len()==before.len(),forall|k:int| 0<=k<before.len() && k!={i} && k!={j} ==> #[trigger] after[k]==before[k],
{{
    reference::translation(before,after,loc,store);
}}
}} // verus!
"""
    out=head.encode()+raw+tail.encode();need(out.split(b'// BEGIN EXACT EMISSION\n')[1].split(b'// END EXACT EMISSION\n')[0]==raw,'erasure mismatch');return out
def controls(ops,raw):
    def changed(x,a,b):
        need(a in x,'test anchor missing');return x.replace(a,b,1)
    tests=[
      ('wrong-WAT-identity',lambda:identity('WAT','0'*64,historical.WAT)),
      ('wrong-emitted-part-identity',lambda:identity('emitted part','0'*64,historical.PART)),
      ('stale-proof-profile',lambda:identity('independent bridge','0'*64,PROOF)),
      ('unknown-op',lambda:plan(ops+['Instr::Unreachable'],raw)),
      ('source-stack-underflow',lambda:plan(['Instr::I32And']+ops,raw)),
      ('changed-source-operation',lambda:plan([('Instr::I32Add' if x=='Instr::I32And' else x) for x in ops],raw)),
      ('missing-tee',lambda:plan([x for x in ops if 'Tee' not in x],raw)),
      ('substituted-local',lambda:plan([('Instr::LocalGet(2)' if x=='Instr::LocalGet(3)' else x) for x in ops],raw)),
      ('swapped-statements',lambda:plan(ops,b''.join(reversed(raw.splitlines(True))))),
      ('changed-output-slot',lambda:plan(ops,changed(raw,b'x[5]=',b'x[6]='))),
      ('changed-input-slot',lambda:plan(ops,raw.replace(b'x[2]',b'x[0]'))),
      ('changed-bit-op',lambda:plan(ops,changed(raw,b'&',b'|'))),
      ('unknown-width',lambda:plan(ops,changed(raw,b'as u32',b'as u16'))),
      ('extra-statement',lambda:plan(ops,raw+b'x[0]=x[0];\n')),
      ('same-grammar-different-profile',lambda:plan(ops,raw.replace(b'x[4]=',b'x[4] =',1))),
    ]
    result=[]
    for n,f in tests:
        try:f()
        except (ValueError,UnicodeError):result.append(n)
        else:raise ValueError('incorrect acceptance: '+n)
    return result
def derive(wat,guest=None,receipt=None):
    identity('WAT',sha(wat.read_bytes()),historical.WAT)
    identity('independent bridge',sha((HERE/'w03_realloc_slots.rs').read_bytes()),PROOF)
    identity('checker',sha((HERE/'check_w03_realloc_slots.py').read_bytes()),ORIGIN)
    if guest:identity('emitted part',sha((guest/'src/part0.rs').read_bytes()),historical.PART)
    historical.check(wat,guest,receipt)
    if guest:raw=(guest/'src/part0.rs').read_bytes()[632:845]
    else:raw=historical.section((HERE/'w03_realloc_slots.rs').read_bytes(),b'// BEGIN EXACT 213 BYTES\n',b'// END EXACT 213 BYTES\n')
    ops=historical.opcodes(wat.read_bytes());p=plan(ops,raw);out=render(p,raw)
    return p,out,controls(ops,raw)
if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--wat',type=Path,default=ROOT/'tests/guests/preview2-env-children.wat')
    parser.add_argument('--guest',type=Path);parser.add_argument('--receipt',type=Path)
    parser.add_argument('--write',type=Path,help='create a fresh proof-overlay file; otherwise require the checked-in overlay to match')
    a=parser.parse_args();p,out,tests=derive(a.wat,a.guest,a.receipt)
    if a.write:
        need(not a.write.exists() and not (a.guest and (a.write.resolve()==a.guest.resolve() or a.guest.resolve() in a.write.resolve().parents)),'output must be fresh and outside the guest')
        with a.write.open('xb') as f:f.write(out)
    else:need((HERE/'w03_realloc_contract.rs').read_bytes()==out,'generated overlay is stale')
    print(json.dumps({'plan':p,'overlay_sha256':sha(out),'rejected_controls':tests,'actual_guest_rechecked':bool(a.guest)},sort_keys=True))
