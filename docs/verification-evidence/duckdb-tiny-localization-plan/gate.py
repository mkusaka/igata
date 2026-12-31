#!/usr/bin/env python3
"""Exact test-only staged fixture gate, no raw path or panic value published."""
import hashlib,json,re
CASES={'staged_positive':None,'staged_wrong_count':'host_count','staged_wrong_null':'slot_null','staged_wrong_reloc':'relocation_word'}
COMMON={
 'duckdb_init_host::tests::bounded_program_name_never_partially_writes_on_failure',
 'duckdb_init_host::tests::malformed_or_unrecognized_calls_fail_without_registration',
 'duckdb_init_host::tests::registers_only_known_bounded_metadata',
 'duckdb_table_fixture::tests::checks_binding_order_before_global_rewrites',
 'duckdb_table_fixture::tests::checks_counts_for_direct_host_calls_only',
 'duckdb_table_fixture::tests::rejects_slot_mutations_before_installing_any_slots'}
SITES=('table_grow','slot_null','relocation_word','host_count')
PREFIX='IGATA_DUCKDB_TINY_SITE '
def require(c,msg):
    if not c:raise ValueError(msg)
def sha(b):return hashlib.sha256(b).hexdigest()
def unique(items):
    out={}
    for k,v in items:require(k not in out,'duplicate marker key');out[k]=v
    return out
def text(b):
    require(type(b) is bytes and len(b)<=8192,'raw diagnostic bound')
    return b.decode('utf-8','strict')
def inventory(raw,code):
    t=text(raw);rows=re.findall(r'(?m)^([A-Za-z0-9_:]+): test$',t)
    require(code==0 and len(rows)==10 and set(rows)==COMMON|set(CASES) and len(set(rows))==len(rows),'exact four staged and six common list')
    require(re.findall(r'(?m)^(\d+) tests?, (\d+) benchmarks?$',t)==[('10','0')],'test inventory summary')
    return {'count':10,'names':sorted(rows),'raw_sha256':sha(raw)}
def selected(case,code,stdout,stderr,sites,binary_sha):
    require(case in CASES and re.fullmatch(r'[0-9a-f]{64}',binary_sha) is not None and tuple(sites)==SITES,'case, binary or site identity')
    s,e=text(stdout),text(stderr);bad=CASES[case];verdict='FAILED' if bad else 'ok'
    require(code==(101 if bad else 0),'exact child return')
    require(re.findall(r'(?m)^running (\d+) tests?$',s)==['1'],'exact selected test count')
    require(re.findall(r'(?m)^test ([A-Za-z0-9_:]+) \.\.\. (ok|FAILED)$',s)==[(case,verdict)],'exact selected case row')
    sums=re.findall(r'(?m)^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;',s)
    require(sums==[(verdict,'0' if bad else '1','1' if bad else '0','0','0','9')],'exact libtest selected result')
    expected=[]
    for site in SITES:
        expected.append((site,'enter',site!=bad))
        if site==bad:break
        expected.append((site,'ok',True))
    marks=[json.loads(line.removeprefix(PREFIX),object_pairs_hook=unique) for line in e.splitlines() if line.startswith(PREFIX)]
    require(e.count(PREFIX)==len(marks)==len(expected),'exact marker inventory')
    for mark,(site,event,equal) in zip(marks,expected):
        require(set(mark)=={'case','site','event','line','equal','count_actual','count_expected'} and mark['case']==case and mark['site']==site and mark['event']==event and type(mark['line']) is int and mark['line']==sites[site]['line'] and type(mark['equal']) is bool and mark['equal']==equal,'marker identity and expected progression')
        if sites[site]['kind']=='count':
            v=mark['count_actual'];w=mark['count_expected']
            require(type(v) is int and type(w) is int and 0<=v<=2**32 and 0<=w<=2**32,'bounded counts')
            require((v,w)==((1,1) if site=='table_grow' else (4,3 if bad=='host_count' else 4)),'exact count observation')
        else:require(mark['count_actual'] is None and mark['count_expected'] is None,'no raw memory or table value')
    panic=e.count('panicked at')
    labels=re.findall(r'(?m)assertion [^\r\n]{1,100} failed: (tiny_[a-z_]+)$',e)
    require(panic==(1 if bad else 0) and labels==([f'tiny_{bad}'] if bad else []),'precise original assertion panic marker only')
    return {'case':case,'exit':code,'binary_sha256':binary_sha,'stages':marks,'intentional_failure_site':bad,'stdout_sha256':sha(stdout),'stderr_sha256':sha(stderr),'stdout_bytes':len(stdout),'stderr_bytes':len(stderr)}
def aggregate(original_tiny,inventory_receipt,results,binary_sha):
    require(original_tiny.get('accepted') is True and original_tiny.get('profile')=='tiny' and original_tiny['oracle']['summary']==['ok',8,0,0,0,0] and original_tiny['facts']['child_exit']==0 and original_tiny['facts']['guard']=='none','unchanged original tiny oracle hard gate')
    require(set(inventory_receipt['names'])==COMMON|set(CASES),'inventory identity')
    require([r['case'] for r in results]==list(CASES) and all(r['binary_sha256']==binary_sha and r['intentional_failure_site']==CASES[r['case']] and r['exit']==(101 if CASES[r['case']] else 0) for r in results),'exact four-case aggregate')
    return {'status':'actual_tiny_localization_gate_complete','original_tiny_exact_cases':8,'staged_positive':1,'intended_mutants':3,'binary_sha256':binary_sha,'official_giant_cause_known':False,'production_changed':False}
