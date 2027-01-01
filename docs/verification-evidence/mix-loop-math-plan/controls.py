"""Mix-only fixed import and complete-capture metadata controls. No process invocation."""
from gate import require
CAP=256*1024
def module_lines(text):
    return [line.strip() for line in text.splitlines()
            if line.strip().startswith(('mod ','pub mod ','#[path'))]
def use_lines(text):
    return [line.strip() for line in text.splitlines() if line.strip().startswith('use ')]
def validate_imports(p,n,core):
    require(module_lines(p)==['#[path = "wasm_semantics.rs"]','pub mod wasm_semantics;'] and
            use_lines(p)==['use vstd::prelude::*;','use wasm_semantics::*;'],'positive_import_identity')
    require(module_lines(n)==['mod wasm_mix_loop;'] and use_lines(n)==['use vstd::prelude::*;',
            'use wasm_mix_loop::*;','use wasm_mix_loop::wasm_semantics::*;'],'negative_import_identity')
    require(module_lines(core)==[] and use_lines(core)==['use vstd::prelude::*;'],'core_import_identity')
def admitted(r,exit_code):
    return (type(r) is dict and set(r)=={'launched','eof','quiescent','exit','limit','raw'} and
            r['launched'] is True and r['eof'] is True and r['quiescent'] is True and
            type(r['exit']) is int and r['exit']==exit_code and r['limit']=='none' and
            type(r['raw']) is bytes and len(r['raw'])<=CAP)
def run(p,n,core):
    validate_imports(p,n,core)
    bads=[
        (p.replace('#[path = "wasm_semantics.rs"]','#[path="wasm_semantics.rs"]',1),n,core),
        (p.replace('wasm_semantics.rs','other.rs',1),n,core),
        (p+'\nmod other;\n',n,core),(p+'\nuse other::*;\n',n,core),
        (p,n.replace('mod wasm_mix_loop;','mod other;',1),core),
        (p,'#[path = "other.rs"]\n'+n,core),(p,n+'\nuse other::*;\n',core),
        (p,n,core+'\nmod other;\n'),(p,n,core+'\nuse other::*;\n')]
    refused=0
    for a,b,d in bads:
        try:validate_imports(a,b,d)
        except ValueError:refused+=1
        else:raise AssertionError('import_control_accepted')
    positive={'launched':True,'eof':True,'quiescent':True,'exit':0,'limit':'none','raw':b'synthetic'}
    negative={**positive,'exit':1}
    exact_cap={**positive,'raw':b'x'*CAP}
    require(admitted(positive,0) and admitted(negative,1) and admitted(exact_cap,0),'capture_control_baseline')
    bad=[{**positive,'launched':False},{**positive,'eof':False},{**positive,'quiescent':False},
         {**positive,'exit':True},{**positive,'exit':1},{**positive,'exit':-9},
         {**positive,'limit':'timeout'},{**positive,'limit':'guard'},
         {**positive,'limit':'capture'},{**positive,'limit':'ownership'},
         {**positive,'raw':b'x'*(CAP+1)},{**positive,'raw':'synthetic'},
         {**positive,'extra':True},{k:v for k,v in positive.items() if k!='raw'}]
    require(not any(admitted(r,0) for r in bad),'capture_control_accepted')
    require(refused==9 and len(bad)==14,'control_inventory')
    return {'import_accepts':1,'import_refusals':9,'capture_accepts':3,'capture_refusals':14,
            'actual_invocations':0,'accepted_proof_results':0}
