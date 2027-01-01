#!/usr/bin/env python3
"""Bounded tiny-only structural result qualification; no value or path projection."""
import hashlib,json,re
from pathlib import PurePosixPath
TRAPS=frozenset(["Unreachable","NullReference","ArrayOutOfBounds","InvalidReference","MemoryOutOfBounds","UnalignedAtomic","WaitOnUnsharedMemory","TableOutOfBounds","IntegerDivisionByZero","IntegerOverflow","InvalidConversionToInteger","IndirectCallTypeMismatch","UninitializedElement","StackOverflow","FuelExhausted","DeadlineExceeded","Cancelled","ResourceLimitExceeded","Exit","UnknownImport","InvalidArguments","ComponentLocked","UnknownExport","UncaughtException","UnhandledSuspension","InvalidException","HostException"])
CASES={'site31_bulk_empty':('returned_ok',0,None,0),
       'site31_pair_nonempty':('returned_ok',2,None,101),
       'site31_indirect_err':('returned_err',None,'UninitializedElement',101)}
MAX=2**32
TAG='site31_original_result'
def require(ok,reason):
    if not ok:raise ValueError(reason)
def sha(b):return hashlib.sha256(b).hexdigest()
def unique(items):
    obj={}
    for k,v in items:
        require(k not in obj,'duplicate_key')
        obj[k]=v
    return obj
def record(event,count=None,variant=None):
    return {'event':event,'phase':7,'site':31,'occurrence':1,'count':count,'variant':variant}
def line(row):
    return (json.dumps(row,separators=(',',':'))+'\n').encode('ascii')
def parse(raw):
    require(type(raw) is bytes and len(raw)<=1024,'marker_bound')
    base={'marker_bytes':len(raw),'marker_sha256':sha(raw),'returned_observed':False}
    if raw==b'':return {**base,'marker_status':'missing','event':None,'count':None,'variant':None}
    require(raw.endswith(b'\n'),'marker_incomplete_record')
    lines=raw.splitlines(keepends=True)
    require(len(lines) in (1,2) and all(len(x)<=512 for x in lines),'marker_count')
    rows=[]
    for item in lines:
        row=json.loads(item.decode('ascii','strict'),object_pairs_hook=unique)
        require(type(row) is dict and set(row)==set(record('entered')),'marker_schema')
        require(all(type(row[k]) is int and row[k]==v for k,v in (('phase',7),('site',31),('occurrence',1))),'marker_site_identity')
        require(type(row['event']) is str and row['event'] in ('entered','returned_ok','returned_err'),'marker_event')
        require(item==line(record(row['event'],row['count'],row['variant'])),'marker_canonical')
        rows.append(row)
    require(rows[0]==record('entered'),'entered_identity')
    if len(rows)==1:
        return {**base,'marker_status':'returned_not_observed','event':'entered','count':None,'variant':None}
    row=rows[1]
    if row['event']=='returned_ok':
        require(type(row['count']) is int and 0<=row['count']<=MAX and row['variant'] is None,'ok_shape')
    elif row['event']=='returned_err':
        require(row['count'] is None and type(row['variant']) is str and row['variant'] in TRAPS,'err_shape')
    else:raise ValueError('return_order')
    return {**base,'marker_status':'returned','returned_observed':True,
            'event':row['event'],'count':row['count'],'variant':row['variant']}
def decode(b):
    require(type(b) is bytes and len(b)<=8192,'private_log_bound')
    return b.decode('utf-8','strict')
def inventory(raw,code):
    t=decode(raw)
    rows=re.findall(r'(?m)^([A-Za-z0-9_:]+): test$',t)
    require(type(code) is int and code==0 and len(rows)==len(CASES) and set(rows)==set(CASES)
            and re.findall(r'(?m)^(\d+) tests?, (\d+) benchmarks?$',t)==[('3','0')],'test_inventory')
    return {'count':len(rows),'stdout_sha256':sha(raw)}
def selected(case,code,stdout,stderr,raw,binary_sha):
    require(type(case) is str and case in CASES and type(binary_sha) is str and re.fullmatch(r'[0-9a-f]{64}',binary_sha),'case_binary_identity')
    event,count,variant,expected_code=CASES[case]
    bad=expected_code!=0
    require(type(code) is int and code==expected_code,'child_exit')
    s,e=decode(stdout),decode(stderr);verdict='FAILED' if bad else 'ok'
    require(re.findall(r'(?m)^running (\d+) tests?$',s)==['1']
            and re.findall(r'(?m)^test ([A-Za-z0-9_:]+) \.\.\. (ok|FAILED)$',s)==[(case,verdict)],'selected_test_identity')
    require(re.findall(r'(?m)^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;',s)==[(verdict,'0' if bad else '1','1' if bad else '0','0','0','2')],'selected_summary')
    labels=re.findall(r'(?m)^assertion [^\r\n]{1,100} failed: ([A-Za-z0-9_]+)$',e)
    require(e.count('panicked at')==(1 if bad else 0) and labels==([TAG] if bad else []),'same_original_assertion')
    diagnostic=parse(raw)
    require(diagnostic['marker_status']=='returned' and diagnostic['returned_observed'] is True
            and (diagnostic['event'],diagnostic['count'],diagnostic['variant'])==(event,count,variant),'actual_result_shape')
    return {'case':case,'exit':code,'binary_sha256':binary_sha,'stdout_bytes':len(stdout),'stderr_bytes':len(stderr),
            'stdout_sha256':sha(stdout),'stderr_sha256':sha(stderr),'marker':diagnostic,
            'intended_false_empty_result_assertion':bad}

# The exact historical successful build producer has no test_binary_bytes
# field. The distinct actual Cargo profile receipt carries the measured size.
BUILD_KEYS=frozenset(('exit','elapsed_s','max_child_rss_kib','disk_free_before','disk_free_after',
                     'memory_before','memory_after','compiler_error_count','link',
                     'test_executable','test_binary_sha256','linker_comment','mold_comment_observed'))
PROFILE_KEYS=frozenset(('profile','libraries','test_binary_sha256','test_binary_bytes','test_artifacts','build_finished'))
def is_hash(s):return type(s) is str and re.fullmatch(r'[0-9a-f]{64}',s) is not None
def build_receipt(br,flags,mold):
    require(type(br) is dict and set(br) in (BUILD_KEYS,BUILD_KEYS|{'cgroup_event_delta'}),'historical_build_schema')
    require(type(br['exit']) is int and br['exit']==0 and type(br['compiler_error_count']) is int and br['compiler_error_count']==0 and br['mold_comment_observed'] is True,'historical_build_exit')
    require(type(br['linker_comment']) is str and type(br['link']) is dict and set(br['link'])=={'mode','rustflags','mold_version','code_model','rustc'},'historical_link_schema')
    link=br['link']
    require(link['mode']=='explicit mold, single linker thread' and link['code_model']=='large' and type(link['rustflags']) is list and link['rustflags']==flags and type(link['mold_version']) is str and link['mold_version'].startswith(mold) and type(link['rustc']) is str,'historical_link_identity')
    require(type(br['test_executable']) is str and is_hash(br['test_binary_sha256']),'historical_binary_fields')
    p=PurePosixPath(br['test_executable'])
    require(not p.is_absolute() and p.as_posix()==br['test_executable'] and len(p.parts)>=2 and p.parts[0]=='target' and '..' not in p.parts,'relative_test_executable')
    return p.as_posix()
def binary_identity(br,profile,actual_sha,actual_bytes):
    require(type(profile) is dict and set(profile)==PROFILE_KEYS,'actual_profile_schema')
    require(type(profile['profile']) is dict and type(profile['libraries']) is dict and len(profile['libraries'])==4
            and type(profile['test_artifacts']) is int and profile['test_artifacts']==1 and profile['build_finished'] is True,'actual_profile_identity')
    require(is_hash(actual_sha) and is_hash(profile['test_binary_sha256']) and is_hash(br['test_binary_sha256'])
            and actual_sha==profile['test_binary_sha256']==br['test_binary_sha256'],'independent_binary_hashes')
    require(type(actual_bytes) is int and actual_bytes>0 and type(profile['test_binary_bytes']) is int and profile['test_binary_bytes']==actual_bytes,'independent_profile_size')
