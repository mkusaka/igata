#!/usr/bin/env python3
"""No compiler/guest/native execution: exact source erasure and marker/parser controls."""
import json,copy
import instrument as ins,localization_gate as g
def run(giant,tiny):
    transformed,site_map=ins.render(giant)
    tiny_transformed=ins.render_tiny(tiny)
    assert site_map=={str(k):v for k,v in g.SITES.items()}
    # Actual media do not enter diagnostic records; use finite synthetic counts here.
    def marker(event,phase,site,counts,actual=None,expected=None):
        return {'event':event,'phase':phase,'site':site,'occurrence':counts[site-1] if site else 0,'count_actual':actual,'count_expected':expected,'sum_actual':None,'sum_expected':None,'site_counts':counts.copy()}
    def raw(rows):return ''.join(json.dumps(x,separators=(',',':'))+'\n' for x in rows).encode()
    def records(case):
        wanted,phase=g.TINY_CASES[case];counts=[0]*33;rows=[]
        for j in range(1,9):
            rows.append(marker('phase',j,0,counts))
            site={3:19,4:23,6:25,8:32}.get(j)
            if site:
                counts[site-1]+=1
                if j==phase:
                    rows.append(marker('first_failure',j,site,counts,4 if site==32 else None,3 if site==32 else None));return rows
        rows.append(marker('complete',8,0,counts));return rows
    def stdio(case):
        site,phase=g.TINY_CASES[case];bad=site is not None;v='FAILED' if bad else 'ok'
        out=f'running 1 test\ntest {case} ... {v}\ntest result: {v}. {0 if bad else 1} passed; {1 if bad else 0} failed; 0 ignored; 0 measured; 9 filtered out;\n'.encode()
        label={32:'tiny_host_count',23:'tiny_slot_null',25:'tiny_relocation_word'}.get(site)
        err=f"thread 'fixture' panicked at fixture.rs:1:1:\nassertion left == right failed: {label}\n".encode() if bad else b''
        return 101 if bad else 0,out,err
    accepted=0;refused=0
    def no(fn):
        nonlocal refused
        try:fn()
        except (ValueError,UnicodeError,KeyError):refused+=1
        else:raise AssertionError('adverse marker accepted')
    for case in g.TINY_CASES:
        code,stdout,stderr=stdio(case);rows=records(case)
        result=g.tiny_selected(case,code,stdout,stderr,raw(rows),'a'*64);assert result['case']==case;accepted+=1
        no(lambda:g.tiny_selected(case,1-code,stdout,stderr,raw(rows),'a'*64))
        no(lambda:g.tiny_selected(case,code,stdout,stderr,raw(rows[:-1]),'a'*64))
        no(lambda:g.tiny_selected(case,code,stdout,stderr,raw(rows),'bad'))
        no(lambda:g.tiny_selected(case,code,stdout.replace(case.encode(),b'wrong'),stderr,raw(rows),'a'*64))
        for modify in (lambda x:x[0].update(phase=2),lambda x:x[-1].update(site=99),lambda x:x[-1].update(count_actual='private'),lambda x:x[-1].update(extra='private'),
                       lambda x:x[-1]['site_counts'].__setitem__(2,1),lambda x:x[-1].update(occurrence=99)):
            bad=copy.deepcopy(rows);modify(bad)
            no(lambda:g.tiny_selected(case,code,stdout,stderr,raw(bad),'a'*64))
    # A phase marker contains only cumulative site counters from previous phase.
    count=[1]*33;count[1]=0
    rows=[];running=[0]*33
    for phase in range(1,9):
        rows.append(marker('phase',phase,0,running))
        for site in g.GIANT_PHASE[phase]:
            if site!=2:running[site-1]=count[site-1] # finite synthetic total
    rows.append(marker('complete',8,0,running))
    facts={'build_verified':True,'binary_identity':'verified','format_verified':True,'launch_attempted':True,'guard':'none','child_exit':0}
    observed={'accepted':True,'facts':facts,'oracle':{'summary':['ok',7,0,0,0,0]}}
    assert g.official(raw(rows),observed,count)['status']=='original_oracle_pass_and_complete_markers';accepted+=1
    no(lambda:g.official(raw(rows[:-1]),observed,count))
    no(lambda:g.official(raw(rows)+b'{"path":"private"}\n',observed,count))
    # A mismatch site is exceptional only on failure, not a successful path.
    failed=copy.deepcopy(rows[:6]);v=failed[-1]['site_counts'].copy();v[1]=1;v[0]=1
    failed.append(marker('first_failure',6,2,v))
    fail_obs={'accepted':False,'facts':{**facts,'child_exit':101},'oracle':{'summary':['FAILED',6,1,0,0,0]}}
    assert g.official(raw(failed),fail_obs,count)['status']=='original_oracle_failure_localized';accepted+=1
    assert g.official(raw(failed[:-1]),fail_obs,count)['status']=='official_not_localized';accepted+=1
    assert g.official(raw(failed),{**fail_obs,'facts':{**facts,'child_exit':None,'guard':'oom'}},count)['status']=='official_not_localized';accepted+=1
    # Nested unwrap before outer site: only one first failure can be published.
    nested=copy.deepcopy(rows[:4]);v=nested[-1]['site_counts'].copy();v[21]=1;v[22]=1
    nested.append(marker('first_failure',4,22,v))
    assert g.parse(raw(nested),'giant',count)['failure']['site']==22;accepted+=1
    no(lambda:g.parse(raw(nested+[marker('first_failure',4,23,v)]),'giant',count))
    no(lambda:g.parse(raw(rows).replace(b'"phase":1',b'"phase":1,"phase":1',1),'giant',count))
    no(lambda:g.parse(b'\xff\n','giant',count));no(lambda:g.parse(b'x'*8193,'giant',count))
    no(lambda:ins.render(giant+b' '));no(lambda:ins.render_tiny(tiny+b' '))
    return {'status':'source_and_parser_controls_only','accepted':accepted,'refused':refused,'actual_native':0,'giant_sha256':ins.sha(transformed),'tiny_sha256':ins.sha(tiny_transformed),'site_count':33,'original_assertions':19,'original_unwraps':13,'original_panic':1}
