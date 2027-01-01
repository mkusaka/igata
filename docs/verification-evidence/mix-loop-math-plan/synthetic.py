#!/usr/bin/env python3
"""No compiler/solver: synthetic exact accepted and rejected parser inputs."""
import copy
from gate import parse,sha,complete
def run(cases,sources):
    accepted=rejected=0
    def no(fn):
        nonlocal rejected
        try:fn()
        except (ValueError,UnicodeError):rejected+=1
        else:raise AssertionError('adverse control accepted')
    for c in cases:
        text=sources[c['id']];v=c['positive_exact'] or c['positive_minimum']
        n=len(c['negative_expected'])
        p=f'verification results:: {v} verified, 0 errors\n'.encode()
        blocks=[]
        for d in c['negative_expected']:
            line=d['line'];col=d['column'];source_line=text.splitlines()[line-1]
            decl=max(i for i,l in enumerate(text.splitlines(),1) if l.startswith('proof fn '+d['function']+'('))
            blocks.append(f"error: postcondition not satisfied\n --> {c['negative_name']}:{line}:{col}\n  |\n{decl} | proof fn {d['function']}()\n  |       ---- at the end of the function body\n{line} | {source_line}\n  |             ^ failed this postcondition\n\n")
        tail=f'verification results:: {v} verified, {n} errors\nerror: aborting due to {n} previous errors\n'
        z=(''.join(blocks)+tail).encode()
        assert parse(c,'positive',0,p,text)['verified']==v;accepted+=1
        assert len(parse(c,'negative',1,z,text,v)['intended'])==n;accepted+=1
        # Some actual Verus failures show final statements instead of a declaration.
        no_fn=z.replace(('proof fn '+c['negative_expected'][0]['function']+'()').encode(),b'{ body(); }',1)
        assert len(parse(c,'negative',1,no_fn,text,v)['intended'])==n;accepted+=1
        for raw,code in [(p+p,0),(b'warning: something\n'+p,0),(b'rlimit exceeded\n'+p,0),(p,1),(b'unknown\n'+p,0),(p+b'afterwards\n',0),(f'verification results:: {v-1} verified, 0 errors\n'.encode(),0)]:
            no(lambda:parse(c,'positive',code,raw,text))
        for raw,code in [(z,0),(z.replace(b'failed this postcondition',b'failed assertion',1),1),(z.replace(b'error: postcondition not satisfied',b'error: assertion failed',1),1),
                         (z.replace(c['negative_name'].encode(),b'other.rs',1),1),(z.replace(b':13\n',b':14\n',1),1),
                         ((''.join(blocks[1:])+tail).encode(),1),((blocks[0]*2+''.join(blocks[2:])+tail).encode(),1),
                         (z.replace(b'previous errors',b'previous error'),1),(z.replace(b'at the end of the function body',b'wrong scope',1),1),
                         (z.replace(b'proof fn ',b'proof fn fake_',1),1), (z.replace(b'ensures ',b'ensures false ',1),1), (b'file:///example/private/item\n'+z,1),
                         (b'\xff'+z,1)]:
            no(lambda:parse(c,'negative',code,raw,text,v))
        no(lambda:parse(c,'negative',1,z,text,v+1))
        no(lambda:parse(c,'positive',0,p,text+' '))
        bad=copy.deepcopy(c);bad['negative_expected'][0]['line']+=1
        no(lambda:parse(bad,'positive',0,p,text))
        if c['known_note_templates']:
            template='\n\n'.join(c['known_note_templates'])+'\n\n'
            assert parse(c,'positive',0,template.encode()+p,text)['note_count']==len(c['known_note_templates']);accepted+=1
            no(lambda:parse(c,'positive',0,template.replace('wasm_semantics.rs','unknown.rs',1).encode()+p,text))
            no(lambda:parse(c,'positive',0,c['known_note_templates'][0].encode()+b'\n\n'+p,text))
            no(lambda:parse(c,'positive',0,template.encode()+template.encode()+p,text))
        else:
            no(lambda:parse(c,'positive',0,b'note: automatically chose triggers for this expression:\n --> example.rs:1:1\n'+p,text))
    result={c['id']:True for c in cases}
    assert complete(cases,result)
    for c in cases:
        assert not complete(cases,{k:v for k,v in result.items() if k!=c['id']});rejected+=1
        assert not complete(cases,{**result,c['id']:False});rejected+=1
    assert not complete(cases,{**result,'extra':True});rejected+=1
    return {'accepted_synthetic_cases':accepted,'rejected_adverse_controls':rejected,'solver_invocations':0,'ordinary_invocations':0}

def guard_controls():
    import time
    from guard import Guard,Stop,OOM_KEYS,MIN_FREE,MIN_RAM,MAX_GROWTH
    base={'free':MIN_FREE+1,'used':100,'ram':MIN_RAM+1,'headroom':None,**{k:0 for k in OOM_KEYS}}
    def fake(obs,expired=False):
        g=Guard.__new__(Guard);g.initial=base.copy();g.minimum_free=base['free'];g.minimum_ram=base['ram'];g.peak_growth=0;g.deadline=time.monotonic()+(-1 if expired else 30)
        g.observe=lambda:obs
        return g
    assert fake(base).check()==base
    failures=0
    for obs in ({**base,'free':MIN_FREE-1},{**base,'ram':MIN_RAM-1},{**base,'headroom':MIN_RAM-1},
                {**base,'used':100+MAX_GROWTH+1},{**base,'cgroup_oom':1},{**base,'cgroup_oom_kill':1},
                {**base,'system_oom_kill':1},{**base,'oom_cgroup_dev':1},{**base,'oom_cgroup_inode':1},
                {**base,'cgroup_oom':None},{**base,'cgroup_oom':-1}):
        try:fake(obs).check()
        except Stop:failures+=1
        else:raise AssertionError('resource control accepted')
    try:fake(base,True).check()
    except Stop:failures+=1
    else:raise AssertionError('deadline accepted')
    return {'guard_accepts':1,'guard_refusals':failures}
