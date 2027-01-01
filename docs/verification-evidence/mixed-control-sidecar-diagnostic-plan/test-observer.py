"""Synthetic diagnostic-only checks, no actual child or private log access."""
import hashlib
import importlib.util
import itertools
import json
import os
from pathlib import Path
import stat
from types import SimpleNamespace
from unittest.mock import patch

def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    m=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m

def exercise(m,o):
    def enc(j):return json.dumps(j,sort_keys=True,separators=(',',':')).encode()
    def raw(stage,why='positive_verdict',other=None):
        return enc({'event':'CFG_PROOFS_FAILED','reason':why,'stage':stage})+b'\n'+enc({'event':'CFG_REFUSED','code':other or why})+b'\n'
    def row(b,exit=1):return {'exit':exit,'bytes':len(b),'raw_sha256':hashlib.sha256(b).hexdigest()}
    def obs(s):return o.parse_events(row(s),s)
    accepted=0
    modes=[({},'solver_input_recorded'),({'exit':1,'bytes':10,'raw_sha256':'b'*64},'solver_process_returned')]
    cases=[({'stage':'inputs'},'input_checks')]+[({'stage':'reconstruct','case':x},'reconstruct_entered') for x in o._EXPORT]+[(dict(stage=x,case=c,source_sha256='a'*64,**d),label) for x,c,(d,label) in itertools.product(o._EXPORT,o._CASE,modes)]
    for stage,checkpoint in cases:
        v=obs(raw(stage))
        assert v['status']=='not_verified' and v['last_checkpoint']==checkpoint
        accepted+=1
    base=raw({'stage':'inputs'})
    bads=[b'',base+b'\n',base.rstrip(),b'\xff'+base,base+base,
          base.replace(b'"event":',b'"event":"x","event":',1),
          base.replace(b'":',b'": ',1),base.replace(b'CFG_PROOFS_FAILED',b'CFG_PROOFS_ACCEPTED'),
          base.replace(b'CFG_REFUSED',b'CFG_ACCEPTED'),raw({'stage':'inputs'},'private/path'),
          raw({'stage':'inputs'},'positive_verdict','negative_verdict'),
          raw({'stage':'inputs','extra':'private'}),raw({'stage':'reconstruct','case':'unknown'}),
          raw({'stage':'Pick','case':'producer','source_sha256':'x'}),
          raw({'stage':'Pick','case':'unknown','source_sha256':'a'*64}),
          raw({'stage':'Pick','case':'producer','source_sha256':'a'*64,'exit':0,'bytes':0,'raw_sha256':'a'*64,'extra':0}),
          raw({'stage':'Pick','case':'producer','source_sha256':'a'*64,'exit':True,'bytes':0,'raw_sha256':'a'*64}),
          raw({'stage':'Pick','case':'producer','source_sha256':'a'*64,'exit':256,'bytes':0,'raw_sha256':'a'*64}),
          raw({'stage':'Pick','case':'producer','source_sha256':'a'*64,'exit':0,'bytes':131073,'raw_sha256':'a'*64}),
          raw({'stage':'Pick','case':['producer'],'source_sha256':'a'*64}),
          base.replace(b'"code":"positive_verdict"',b'"code":[]'),b'x'*8193]
    for b in bads:assert obs(b)==o.withheld()
    bindings=[dict(row(base),exit=0),dict(row(base),exit=True),dict(row(base),bytes=len(base)-1),dict(row(base),raw_sha256='c'*64),dict(row(base),stage='wrong'),None]
    for b in bindings:assert o.parse_events(b,base)==o.withheld()
    class Fake:
        O_RDONLY=os.O_RDONLY;O_DIRECTORY=os.O_DIRECTORY;O_NOFOLLOW=os.O_NOFOLLOW;O_NONBLOCK=os.O_NONBLOCK
        def __init__(self,kind):self.kind=kind;self.closes=[];self.reads=0
        def open(self,name,flags,dir_fd=None):
            if dir_fd is None:
                assert name=='mock-root' and flags==(os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
                if self.kind=='bad_dir':raise OSError()
                return 10
            assert name=='prove-sidecars.raw' and dir_fd==10 and flags==(os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
            if self.kind in ('symlink','missing'):raise OSError()
            return 11
        def close(self,f):self.closes.append(f)
        def fstat(self,f):
            assert f==11
            return SimpleNamespace(st_mode=stat.S_IFIFO if self.kind=='fifo' else stat.S_IFREG,
                st_nlink=2 if self.kind=='hardlink' else 1,st_size=8193 if self.kind=='oversize' else len(base))
        def read(self,f,n):
            assert f==11
            self.reads+=1
            if self.reads==1:return base[:-1] if self.kind=='short' else base
            return b'x' if self.kind=='growth' else b''
    io_accept=io_refuse=0
    for kind in ('valid','bad_dir','symlink','missing','fifo','hardlink','oversize','short','growth','digest'):
        f=Fake(kind)
        with patch.object(o,'os',f):
            got=o.observe('mock-root',row(base if kind!='digest' else base+b'x'))
        if kind=='valid':
            assert got['last_checkpoint']=='input_checks' and got['status']=='not_verified';io_accept+=1
        else:
            assert got==o.withheld();io_refuse+=1
        assert f.closes==([] if kind=='bad_dir' else [10] if kind in ('symlink','missing') else [10,11])
    calls=[]
    def result(s,r):
        calls.append((s,r));return obs(base)
    loader=SimpleNamespace(exec_module=lambda module:None)
    spec=SimpleNamespace(loader=loader);fake=SimpleNamespace(observe=result)
    g=lambda stage='prove-sidecars',rec=True:SimpleNamespace(stage=stage,records={'prove-sidecars':row(base)} if rec else {})
    args=(g(),'/unused/scratch',m.Refused('child_exit'),False)
    valid=refused=unavailable=0
    with patch.object(importlib.util,'spec_from_file_location',return_value=spec),patch.object(importlib.util,'module_from_spec',return_value=fake):
        with patch.object(m,'sha',return_value='1dd627bb7dcd85dbfbd414ec86327fa20fe166294d7e6480a96d3e2633d8357b'):
            for guard,e,good in [(None,m.Refused('child_exit'),False),(g('ordinary'),m.Refused('child_exit'),False),
                (g(),m.Refused('stage_timeout'),False),(g(),m.Refused('cgroup_event'),False),(g(),RuntimeError('child_exit'),False),(g(),m.Refused('child_exit'),True)]:
                assert m.failure_diagnostic(guard,'/unused/scratch',e,good) is None;refused+=1
            assert not calls
            assert m.failure_diagnostic(*args)['last_checkpoint']=='input_checks';valid+=1
            assert len(calls)==1 and calls[0][1]==g().records['prove-sidecars']
            fake.observe=lambda *x:(_ for _ in ()).throw(OSError('private'))
            assert m.failure_diagnostic(*args)==o.withheld();unavailable+=1
            fake.observe=lambda scratch,r:o.withheld() if r is None else result(scratch,r)
            assert m.failure_diagnostic(g(rec=False),'/unused/scratch',m.Refused('child_exit'),False)==o.withheld();unavailable+=1
        with patch.object(m,'sha',return_value='0'*64):
            assert m.failure_diagnostic(*args)==o.withheld();unavailable+=1
    return {'mock_only':True,'modeled_milestones':accepted,'adverse_raw':len(bads),'guard_binding_refused':len(bindings),
            'observer_mock_accept':io_accept,'observer_mock_refuse':io_refuse,'valid_failure_only':valid,
            'suppressed_wrong_context':refused,'withheld_observer_controls':unavailable,'verification_acceptances':0,'actual_child':False}
if __name__=='__main__':
    p=Path(__file__).parent
    print(json.dumps(exercise(load('cfg_run',p/'run.py'),load('cfg_observer',p/'failure_observer.py')),sort_keys=True))
