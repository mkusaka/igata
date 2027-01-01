#!/usr/bin/env python3
"""Bounded synthetic parser/erasure tests; no compiler/guest/actual marker."""
import json
from pathlib import Path
import site31_gate as gate
import site31_render as render
def identity_checks():
    accepted=refused=0
    flags=['-C','link-arg=-fuse-ld=mold','-C','link-arg=-Wl,--thread-count=1','-C','code-model=large']
    mold='mold 2.30.0';sha='a'*64
    br={'exit':0,'elapsed_s':1.0,'max_child_rss_kib':1,'disk_free_before':1,'disk_free_after':1,
        'memory_before':{},'memory_after':{},'compiler_error_count':0,
        'link':{'mode':'explicit mold, single linker thread','rustflags':flags,'mold_version':mold,'code_model':'large','rustc':'synthetic'},
        'test_executable':'target/debug/deps/site31-companion','test_binary_sha256':sha,'linker_comment':'synthetic','mold_comment_observed':True}
    pr={'profile':{},'libraries':{f'p{i}':{} for i in range(4)},'test_binary_sha256':sha,
        'test_binary_bytes':1024,'test_artifacts':1,'build_finished':True}
    def verify(b=br,p=pr,s=sha,n=1024):
        assert gate.build_receipt(b,flags,mold)=='target/debug/deps/site31-companion'
        gate.binary_identity(b,p,s,n)
    verify();accepted+=1
    verify({**br,'cgroup_event_delta':{'oom':0,'oom_kill':0}});accepted+=1
    def no(fn):
        nonlocal refused
        try:fn()
        except (ValueError,TypeError,KeyError):refused+=1
        else:raise AssertionError('adverse_binary_identity_accepted')
    b=dict(br);del b['test_executable'];no(lambda:verify(b))
    no(lambda:verify({**br,'test_binary_bytes':1024}))
    no(lambda:verify({**br,'exit':False}))
    no(lambda:verify({**br,'compiler_error_count':1}))
    no(lambda:verify({**br,'link':{**br['link'],'mode':'other'}}))
    no(lambda:verify({**br,'mold_comment_observed':False}))
    no(lambda:verify({**br,'link':{**br['link'],'mold_version':'other'}}))
    no(lambda:verify({**br,'link':{**br['link'],'rustflags':[]}}))
    no(lambda:verify({**br,'test_executable':'target/../outside'}))
    no(lambda:verify({**br,'test_binary_sha256':'not-sha'}))
    no(lambda:verify(p={**pr,'test_binary_bytes':1023}))
    p=dict(pr);del p['test_binary_bytes'];no(lambda:verify(p=p))
    no(lambda:verify(p={**pr,'test_binary_sha256':'b'*64}))
    no(lambda:verify(s='b'*64))
    no(lambda:verify(n=True))
    no(lambda:verify(p={**pr,'extra':1}))
    no(lambda:verify(p={**pr,'libraries':{}}))
    no(lambda:verify(p={**pr,'test_artifacts':True}))
    no(lambda:verify({**br,'test_binary_sha256':'b'*64}))
    assert (accepted,refused)==(2,19)
    return accepted,refused

def main():
    if not __debug__:raise RuntimeError('synthetic_checks_require_assertions')
    d=Path(__file__).resolve().parent
    raw=(d/'fixture-plain.rs').read_bytes();helper=(d/'site31-helper.rs').read_bytes()
    assert render.sha(render.render(raw,helper))==render.GENERATED_SHA
    accepted=1;refused=0
    def yes(value):
        nonlocal accepted
        assert value;accepted+=1
    def no(fn):
        nonlocal refused
        try:fn()
        except (ValueError,TypeError,KeyError,UnicodeError):refused+=1
        else:raise AssertionError('adverse_marker_accepted')
    start=gate.line(gate.record('entered'))
    binary='a'*64
    def shape(event,count,variant):return start+gate.line(gate.record(event,count,variant))
    def selected(case):
        event,count,variant,code=gate.CASES[case];bad=code!=0
        verdict='FAILED' if bad else 'ok'
        out=(f'\nrunning 1 test\ntest {case} ... {verdict}\n'
             f'test result: {verdict}. {0 if bad else 1} passed; {1 if bad else 0} failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.00s\n').encode()
        err=b"\nthread 'tiny' panicked at tests/site31.rs:1:1:\nassertion `left == right` failed: site31_original_result\n" if bad else b''
        return [case,code,out,err,shape(event,count,variant),binary]
    for case in gate.CASES:
        args=selected(case)
        r=gate.selected(*args)
        yes(r['case']==case and r['marker']['returned_observed'] is True and r['marker']['count']==gate.CASES[case][1] and r['marker']['variant']==gate.CASES[case][2])
    inventory=('\n'.join(k+': test' for k in gate.CASES)+'\n\n3 tests, 0 benchmarks\n').encode()
    yes(gate.inventory(inventory,0)['count']==3)
    yes(gate.parse(b'')['marker_status']=='missing')
    yes(gate.parse(start)['marker_status']=='returned_not_observed')
    for v in sorted(gate.TRAPS):
        r=gate.parse(shape('returned_err',None,v));assert r['variant']==v and r['count'] is None
    yes(len(gate.TRAPS)==27)
    yes(gate.parse(shape('returned_ok',gate.MAX,None))['count']==gate.MAX)
    no(lambda:render.render(raw+b' ',helper))
    no(lambda:render.render(raw,helper+b' '))
    no(lambda:gate.parse(b'x'))
    no(lambda:gate.parse(start[:-1]))
    no(lambda:gate.parse(start+start+start))
    no(lambda:gate.parse(start+start))
    no(lambda:gate.parse(gate.line(gate.record('returned_ok',0,None))+start))
    no(lambda:gate.parse(start.replace(b'"site":31',b'"site":32')))
    no(lambda:gate.parse(start.replace(b'"phase":7',b'"phase":6')))
    no(lambda:gate.parse(start.replace(b'"occurrence":1',b'"occurrence":2')))
    no(lambda:gate.parse(start.replace(b'"site":31',b'"site":31,"site":31')))
    no(lambda:gate.parse(start.replace(b'"count":null',b'"count":null,"payload":1')))
    no(lambda:gate.parse(start+b' '*1025))
    no(lambda:gate.parse(shape('returned_ok',True,None)))
    no(lambda:gate.parse(shape('returned_ok',-1,None)))
    no(lambda:gate.parse(shape('returned_ok',gate.MAX+1,None)))
    no(lambda:gate.parse(shape('returned_ok',0,'Unreachable')))
    no(lambda:gate.parse(shape('returned_err',0,'Unreachable')))
    no(lambda:gate.parse(shape('returned_err',None,'Exit(42)')))
    no(lambda:gate.parse(shape('returned_err',None,'Unknown')))
    no(lambda:gate.parse(shape('returned_err',None,None)))
    no(lambda:gate.parse(start.replace(b'"phase":7,',b'"phase":7, ')))
    no(lambda:gate.inventory(inventory.replace(b'3 tests',b'4 tests'),0))
    no(lambda:gate.inventory(inventory.replace(b'site31_bulk_empty',b'extra'),0))
    args=selected('site31_pair_nonempty');args[1]=0
    no(lambda:gate.selected(*args))
    args=selected('site31_pair_nonempty');args[4]=b''
    no(lambda:gate.selected(*args))
    args=selected('site31_pair_nonempty');args[4]=start
    no(lambda:gate.selected(*args))
    args=selected('site31_pair_nonempty');args[4]=shape('returned_ok',1,None)
    no(lambda:gate.selected(*args))
    args=selected('site31_indirect_err');args[4]=shape('returned_err',None,'Unreachable')
    no(lambda:gate.selected(*args))
    args=selected('site31_indirect_err');args[3]=args[3].replace(b'site31_original_result',b'wrong')
    no(lambda:gate.selected(*args))
    args=selected('site31_pair_nonempty');args[3]+=b'panicked at'
    no(lambda:gate.selected(*args))
    args=selected('site31_pair_nonempty');args[2]=args[2].replace(b'2 filtered out',b'3 filtered out')
    no(lambda:gate.selected(*args))
    args=selected('site31_bulk_empty');args[5]='x'*64
    no(lambda:gate.selected(*args))
    args=selected('site31_bulk_empty');args[3]=b'x'*8193
    no(lambda:gate.selected(*args))
    assert (accepted,refused)==(9,34)
    ia,ir=identity_checks()
    print('IGATA_SITE31_SYNTHETIC '+json.dumps({'accepted':accepted,'refused':refused,'identity_accepted':ia,'identity_refused':ir,'trap_variants':27,'actual_invokes':0,'actual_giant':False},separators=(',',':')))
if __name__=='__main__':main()
