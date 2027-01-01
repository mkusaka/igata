#!/usr/bin/env python3
"""Bounded failure diagnostics only: never used to accept a proof."""
import collections,hashlib,re
_HEAD=re.compile(r'^(error|warning|note)(?:\[([A-Z][0-9]{4})\])?: (.{0,1024})$')
_LOC=re.compile(r'^\s*-->\s+([^:\r\n]{1,300}):([1-9][0-9]{0,5}):([1-9][0-9]{0,4})\s*$')
_SUM=re.compile(r'^verification results:: ([0-9]{1,6}) verified, ([0-9]{1,6}) errors$')
_FOOT=re.compile(r'^error: aborting due to ([0-9]{1,6}) previous errors?$')
def compact_failed_diag(raw,allowed):
    out={'status':'failed_strict_gate_diagnostic_only','bytes':len(raw),'sha256':hashlib.sha256(raw).hexdigest()}
    if len(raw)>256*1024:return {**out,'parse_state':'oversize_no_diagnostic_counts'}
    try:lines=raw.decode('utf-8','strict').splitlines()
    except UnicodeDecodeError:return {**out,'parse_state':'non_utf8_no_diagnostic_counts'}
    cat_counts=collections.Counter();loc_counts=collections.Counter();unlocated=collections.Counter();sums=[];foot=[];pending=None;long_lines=0;secondary_locations=0
    def flush():
        nonlocal pending
        if pending is not None:
            cat_counts[pending]+=1;unlocated[pending]+=1;pending=None
    def classify(severity,code,msg):
        m=msg.lower()
        if 'recommendation not met' in m or m=='recommendation not satisfied':return 'recommendation'
        if 'rlimit' in m or 'resource limit' in m:return 'resource_limit'
        if severity=='error' and m in {'assertion failed','precondition not satisfied','postcondition not satisfied'}:
            return {'assertion failed':'assertion','precondition not satisfied':'precondition','postcondition not satisfied':'postcondition'}[m]
        if severity=='error' and code is not None:return 'compiler_diagnostic'
        if severity=='note' and 'automatically chose triggers' in m:return 'automatic_trigger_note'
        return {'warning':'other_warning','error':'other_error','note':'other_note'}[severity]
    for line in lines:
        if len(line)>1500:long_lines+=1;continue
        sm=_SUM.fullmatch(line)
        if sm:flush();sums.append([int(sm[1]),int(sm[2])]);continue
        ft=_FOOT.fullmatch(line)
        if ft:flush();foot.append(int(ft[1]));continue
        hd=_HEAD.fullmatch(line)
        if hd:flush();pending=classify(hd[1],hd[2],hd[3]);continue
        loc=_LOC.fullmatch(line)
        if loc and pending is None:secondary_locations+=1;continue
        if re.match(r'^\s*:::\s+',line):secondary_locations+=1;continue
        if loc and pending is not None:
            cat=pending;pending=None;cat_counts[cat]+=1
            item=allowed.get(loc[1]);ln=int(loc[2]);col=int(loc[3])
            if item is not None:
                source_id,cols=item
                if re.fullmatch(r'(?:candidate/[a-z0-9-]+|verification)/[A-Za-z0-9_]+\.rs',source_id) and 1<=ln<=len(cols) and 1<=col<=cols[ln-1]+1:
                    loc_counts[(cat,source_id,ln,col)]+=1;continue
            unlocated[cat]+=1
    flush();ordered=sorted(loc_counts.items());cap=16
    return {**out,'parse_state':'parsed_diagnostic_only','reported_summary':sums[0] if len(sums)==1 else None,'terminal_error_count':foot[0] if len(foot)==1 else None,'category_counts':dict(sorted(cat_counts.items())),'unlocated_counts':dict(sorted(unlocated.items())),'locations':[{'category':c,'source_id':s,'line':l,'column':k,'count':n} for (c,s,l,k),n in ordered[:cap]],'location_rows_omitted':max(0,len(ordered)-cap),'long_lines_skipped':long_lines,'secondary_or_unattributed_locations':secondary_locations}
def aliases(case_id,data,folder,dependency_names):
    result={}
    for name,b in data.items():
        ident=('verification/' if name in dependency_names else 'candidate/'+case_id+'/')+name
        cols=[len(line) for line in b.splitlines()]
        for alias in (name,'./'+name,str(folder/name)):
            if alias in result:raise ValueError('diagnostic_alias_collision')
            result[alias]=(ident,cols)
    return result
def self_test():
    import json
    a={'model.rs':('candidate/test/model.rs',[20]*40),'/runner/pinned/model.rs':('candidate/test/model.rs',[20]*40)}
    def check(raw,expected):
        x=compact_failed_diag(raw,a)
        assert all(x.get(k)==v for k,v in expected.items()),x
        encoded=json.dumps(x)
        assert '/runner/' not in encoded and '/unknown/' not in encoded and 'private_secret' not in encoded
    check(b'error: assertion failed\n --> model.rs:3:4\nverification results:: 4 verified, 1 errors\nerror: aborting due to 1 previous error\n',{'category_counts':{'assertion':1},'reported_summary':[4,1],'terminal_error_count':1,'locations':[{'category':'assertion','source_id':'candidate/test/model.rs','line':3,'column':4,'count':1}]})
    check(b'note: recommendation not met: private_secret\n --> /runner/pinned/model.rs:5:2\nerror: rlimit exceeded\n',{'category_counts':{'recommendation':1,'resource_limit':1},'unlocated_counts':{'resource_limit':1}})
    check(b'warning: private_secret\n --> /unknown/private_secret.rs:3:4\n',{'category_counts':{'other_warning':1},'unlocated_counts':{'other_warning':1},'locations':[]})
    for loc in (b'../model.rs:1:1',b'model.rs:0:1',b'model.rs:41:1',b'model.rs:1:22',b'other.rs:1:2'):
        check(b'error: assertion failed\n --> '+loc+b'\n',{'locations':[],'unlocated_counts':{'assertion':1}})
    check(b'verification results:: 2 verified, 0 errors\nverification results:: 2 verified, 0 errors\n',{'reported_summary':None})
    raw=b''.join(f'error: assertion failed\n --> model.rs:{i}:1\n'.encode() for i in range(1,34))
    check(raw,{'location_rows_omitted':17})
    check(b'\xff',{'parse_state':'non_utf8_no_diagnostic_counts'})
    check(b'x'*(256*1024+1),{'parse_state':'oversize_no_diagnostic_counts'})
    check(b' | error: assertion failed\n'+b'x'*1501+b'\n',{'category_counts':{},'long_lines_skipped':1})
    check(b'error: assertion failed\n --> model.rs:3:4\n ::: /unknown/private_secret.rs:2:3\n --> model.rs:4:5\n',{'locations':[{'category':'assertion','source_id':'candidate/test/model.rs','line':3,'column':4,'count':1}],'secondary_or_unattributed_locations':2})
    return {'diagnostic_controls':14,'accepted_proof_results':0}
