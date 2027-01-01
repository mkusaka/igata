#!/usr/bin/env python3
"""In-memory guard boundary controls only; no actual process/resource probe."""
import json
from types import SimpleNamespace
from unittest.mock import patch
import site31_guard as sg
def main():
    if not __debug__:raise RuntimeError('synthetic_checks_require_assertions')
    class P:
        def __init__(self,dev=1):self.dev=dev
        @property
        def parent(self):return P()
        def stat(self):return SimpleNamespace(st_dev=self.dev)
        def __truediv__(self,name):return self
    oom={'dev':1,'ino':3,'events':{'oom':0,'oom_kill':0},'system':0}
    base={'schema':1,'start_monotonic':0,'free':sg.FREE+sg.OWNED,'oom':oom}
    state={'oom':oom,'ram':sg.RAM,'free':sg.FREE,'owned':sg.OWNED,'now':1}
    accepted=0;refused=0
    def yes(ok):
        nonlocal accepted
        assert ok;accepted+=1
    def no(fn):
        nonlocal refused
        try:fn()
        except RuntimeError:refused+=1
        else:raise AssertionError('adverse_guard_accepted')
    def fake_counters():return {'oom':state['oom'],'ram':state['ram']}
    def fake_free(path):return SimpleNamespace(free=state['free'])
    with patch.object(sg,'counters',fake_counters),patch.object(sg,'allocated',lambda p:state['owned']),patch.object(sg,'setup_devices',lambda:{1}),patch.object(sg.shutil,'disk_usage',fake_free),patch.object(sg.time,'monotonic',lambda:state['now']):
        guard=sg.Guard(P(),P(),base)
        yes(guard.receipt()['peak_owned']==sg.OWNED and guard.receipt()['peak_growth']==sg.OWNED and guard.receipt()['minimum_free']==sg.FREE and guard.receipt()['minimum_ram']==sg.RAM)
        calls=[]
        def guarded(command,cwd,env,logs,name,watch,budget,cap):
            calls.append((name,budget,cap))
            return {'status':'accepted','reason':None}
        m=SimpleNamespace(CAP=2**31,memory=lambda:{},guarded=guarded)
        guard.attach(m)
        m.guarded([],P(),{},P(),'compiler-build',P(),900,2**31)
        yes(calls[-1]==('compiler-build',600,sg.COMPILER))
        m.guarded([],P(),{},P(),'companion-build',P(),900,2**31)
        yes(calls[-1]==('companion-build',240,sg.TINY))
        no(lambda:sg.Guard(P(),P(2),base))
        with patch.object(sg,'setup_devices',lambda:{1,2}):no(lambda:sg.Guard(P(),P(),base))
        state['ram']=sg.RAM-1;no(guard.sample);state['ram']=sg.RAM
        state['free']=sg.FREE-1;no(guard.sample);state['free']=sg.FREE
        state['owned']=sg.OWNED+1;no(guard.sample);state['owned']=sg.OWNED
        state['oom']={**oom,'system':1};no(guard.sample);state['oom']=oom
        state['oom']={**oom,'events':{'oom':0,'oom_kill':1}};no(guard.sample);state['oom']=oom
        state['now']=sg.SECONDS;no(guard.sample);state['now']=1
        bad={**base,'free':sg.FREE+sg.OWNED+1}
        no(lambda:sg.Guard(P(),P(),bad))
        state['now']=-1;no(guard.sample);state['now']=1
    assert (accepted,refused)==(3,10)
    print('IGATA_SITE31_GUARD_SYNTHETIC '+json.dumps({'accepted':accepted,'refused':refused,'actual_commands':0},separators=(',',':')))
if __name__=='__main__':main()
