#!/usr/bin/env python3
"""Synthetic parser/identity checks only; no actual compiler or model checker."""
from copy import deepcopy
from hashlib import sha256
import json
import strict35 as s
def ident(mode,name):
    res={k+'_'+p+'_sha256':v for k,v in [('source',s.MATERIAL[name]),('manifest',s.MANIFEST),('lock',s.LOCK)] for p in ['before','after']}
    res.update(cwd_is_candidate=True)
    if mode=='ordinary':res.update(package_id_is_candidate=True,test_artifact_fresh=False,test_artifact_sha256=sha256(name.encode()).hexdigest())
    else:res.update(harness_is_candidate=True,target_is_case_bound=True)
    return res
def example(mode,name):
    bad=s.EXPECT[name]
    if mode=='ordinary':
        code=101 if bad else 0;v='FAILED' if bad else 'ok'
        txt="running 1 test\n"+("thread 'ordinary::four_row_wiring' (42) panicked at src/lib.rs:1:1:\n"+bad+"\n" if bad else '')+f'test ordinary::four_row_wiring ... {v}\ntest result: {v}. {int(not bad)} passed; {int(bool(bad))} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n'
    else:
        props=[('SUCCESS','bounds check'),('UNREACHABLE','out-of-model branch'),*[(('FAILURE' if label==bad else 'SUCCESS'),label) for label in [s.TAG,s.META,s.OUT]],*[('SATISFIED',label) for label in s.COVERS]]
        code=1 if bad else 0;v='FAILED' if bad else 'SUCCESSFUL'
        txt='Checking harness four_row_fold_selector...\n'+''.join(f'Check {i}: four_row_fold_selector.test.{i}\n    - Status: {status}\n    - Description: "{label}"\n' for i,(status,label) in enumerate(props,1))+'SUMMARY:\nVERIFICATION:- '+v+'\n'
    return mode,name,code,txt.encode(),ident(mode,name)
def replace(row,old,new):
    m,n,c,raw,identity=row;assert raw.count(old)==1,(old,raw);return m,n,c,raw.replace(old,new),identity
def change_id(row,key,value):
    m,n,c,raw,i=row;new=deepcopy(i);new[key]=value;return m,n,c,raw,new
def main():
    rows=[example(mode,name) for mode in ('ordinary','kani') for name in s.EXPECT]
    out=s.aggregate(rows);assert len(out['cases'])==8 and out['ordinary_positive_wiring_count']==270
    rejected=[]
    def reject(label,fn,*args):
        try:fn(*args)
        except (ValueError,UnicodeError):rejected.append(label);return
        raise AssertionError('unexpected acceptance: '+label)
    op,on,_,_,kp,kn,_,_=rows
    cases=[
        ('missing assertion',replace(kp,s.TAG.encode(),b'unrelated')),
        ('descriptive substring',replace(kp,b'"matching local.set"',b'"not matching local.set"')),
        ('suffix label',replace(kp,s.TAG.encode(),(s.TAG+'suffix').encode())),
        ('unreachable assertion',replace(kp,b'SUCCESS\n    - Description: "'+s.META.encode(),b'UNREACHABLE\n    - Description: "'+s.META.encode())),
        ('unexpected extra failure',replace(kn,b'SUCCESS\n    - Description: "bounds',b'FAILURE\n    - Description: "bounds')),
        ('wrong intended failure',replace(kn,s.TAG.encode(),s.META.encode())),
        ('duplicate named cover',replace(kp,b'iget index 2',b'iget index 1')),
        ('unknown cover text',replace(kp,b'previous i32.const',b'previous Other')),
        ('unsat cover',replace(kp,b'SATISFIED\n    - Description: "matching local.set',b'UNSATISFIABLE\n    - Description: "matching local.set')),
        ('unknown property',replace(kp,b'UNREACHABLE',b'UNDETERMINED')),
        ('malformed check',replace(kp,b'Check 14:',b'Check malformed:')),
        ('duplicate index',replace(kp,b'Check 14:',b'Check 13:')),
        ('missing description',replace(kp,b'- Description: "bounds check"',b'bad "bounds check"')),
        ('duplicate status',replace(kp,b'UNREACHABLE\n',b'UNREACHABLE\n    - Status: SUCCESS\n')),
        ('contradictory verdict',replace(kp,b'VERIFICATION:- SUCCESSFUL',b'VERIFICATION:- FAILED\nVERIFICATION:- SUCCESSFUL')),
        ('run tool error',replace(kp,b'SUMMARY:\n',b'error: compiler failed later\nSUMMARY:\n')),
        ('unsupported',replace(kp,b'SUMMARY:\n',b'warning: unsupported construct\nSUMMARY:\n')),
        ('wrong exit',(*kn[:2],0,*kn[3:])),
        ('wrong test',replace(op,b'test ordinary::four_row_wiring ...',b'test other ...')),
        ('wrong test count',replace(op,b'running 1 test',b'running 2 tests')),
        ('ignored test',replace(op,b'0 ignored',b'1 ignored')),
        ('no panic',replace(on,b'panicked at',b'did not panic')),
        ('incorrect panic',replace(on,(s.TAG+'\n').encode(),(s.META+'\n').encode())),
        ('extra panic',replace(on,b'running 1 test',b'running 1 test\nthread other panicked at src/lib.rs:3:4:\nother')),
        ('compile fail',(*on[:3],b'error[E0119]: compile failed\n',on[4])),
        ('source drift',change_id(kp,'source_after_sha256','f'*64)),
        ('wrong initial lock',change_id(kn,'lock_before_sha256','0'*64)),
        ('wrong manifest',change_id(kn,'manifest_after_sha256','0'*64)),
        ('wrong cwd',change_id(kn,'cwd_is_candidate',False)),
        ('wrong package',change_id(on,'package_id_is_candidate',False)),
        ('stale artifact',change_id(on,'test_artifact_fresh',True)),
        ('artifact missing',change_id(on,'test_artifact_sha256',None)),
        ('wrong harness',change_id(kp,'harness_is_candidate',False)),
        ('unbound target',change_id(kn,'target_is_case_bound',False)),
    ]
    for label,row in cases:reject(label,s.parse_case,*row)
    reject('missing one case',s.aggregate,rows[:-1])
    reject('duplicate case',s.aggregate,rows+[rows[0]])
    reject('reused ordinary binary',s.aggregate,[rows[0],change_id(rows[1],'test_artifact_sha256',rows[0][4]['test_artifact_sha256']),*rows[2:]])
    print(json.dumps({'status':'synthetic_only_no_ordinary_or_kani_execution','cases':8,'rejected':rejected},sort_keys=True))
if __name__=='__main__':main()
