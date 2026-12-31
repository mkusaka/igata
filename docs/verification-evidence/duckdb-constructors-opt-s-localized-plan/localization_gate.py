#!/usr/bin/env python3
"""Strict private marker parser. Publish only bounded structural facts and digest."""
import json,hashlib,re
MAX=2**32
SITES={1:18,2:20,3:32,4:40,5:42,6:45,7:50,8:51,9:52,10:53,11:55,12:58,13:66,14:67,15:68,16:69,17:70,18:85,19:86,20:88,21:91,22:93,23:93,24:96,25:106,26:107,27:109,28:110,29:111,30:112,31:115,32:118,33:119}
NAMES=('memory_length','memory_content_mismatch','bound_global','bound_table_size','bound_memory_size','bound_global_count','parse_initial','parse_linked','parse_before','parse_after','binding_order','parse_slots','parse_host_counts','expected_host_distinct','expected_host_total','instance_creation','initial_host_empty','table_delta','table_grow','memory_growth_unchanged','linked_global_count','slot_get_unwrap','slot_null','slot_set_unwrap','relocation_invoke','relocation_host_empty','before_snapshot_read','after_snapshot_read','before_snapshot_length','after_snapshot_length','constructors_invoke','host_counts','registered_types')
PHASES=('parse','initial_instance','binding_growth','slot_install','relocation','before_snapshot','constructors','after_snapshot')
GIANT_PHASE={1:set(range(7,16)),2:{3,4,5,6,16,17},3:{18,19,20,21},4:{22,23,24,3,4,5,6},5:{25,26,3,4,5,6},6:{27,28,29,30,1,2},7:{31},8:{1,2,3,4,5,6,32,33}}
TINY_PHASE={1:set(),2:set(),3:{19},4:{23},5:set(),6:{25},7:set(),8:{32}}
COUNT_SITES={1,4,5,6,14,15,17,19,20,21,26,29,30,32,33}
TINY_CASES={'staged_positive':(None,None),'staged_wrong_count':(32,8),'staged_wrong_null':(23,4),'staged_wrong_reloc':(25,6)}
def sha(b):return hashlib.sha256(b).hexdigest()
def require(c,msg):
    if not c:raise ValueError(msg)
def unique(items):
    d={}
    for k,v in items:require(k not in d,'duplicate_key');d[k]=v
    return d
def parse(raw,profile,expected=None):
    require(profile in ('giant','tiny') and type(raw) is bytes and len(raw)<=8192,'marker_scope_bound')
    if not raw:return {'marker_status':'missing','marker_sha256':sha(raw),'marker_bytes':0}
    require(raw.endswith(b'\n'),'incomplete_marker_record')
    ls=raw.decode('ascii','strict').splitlines();require(len(ls)<=9,'marker_count')
    phase=0;counts=[0]*33;rows=[];terminal=None;allowed=GIANT_PHASE if profile=='giant' else TINY_PHASE
    for line in ls:
        require(len(line)<=1024,'marker_line_bound')
        row=json.loads(line,object_pairs_hook=unique)
        require(set(row)=={'event','phase','site','occurrence','count_actual','count_expected','sum_actual','sum_expected','site_counts'},'marker_schema')
        require(terminal is None and row['event'] in ('phase','first_failure','complete'),'marker_event')
        require(all(type(row[k]) is int for k in ('phase','site','occurrence')),'marker_integer')
        require(type(row['site_counts']) is list and len(row['site_counts'])==33 and all(type(n) is int and 0<=n<=MAX for n in row['site_counts']),'marker_counter_shape')
        require(all(type(row[k]) is int and 0<=row[k]<=MAX or row[k] is None for k in ('count_actual','count_expected','sum_actual','sum_expected')),'bounded_numeric_only')
        new=row['site_counts']
        require(all(new[i]>=counts[i] and (new[i]==counts[i] or i+1 in allowed.get(phase,set())) for i in range(33)),'cross_phase_counter_change')
        if expected is not None:require(all(n<=expected[i]+(1 if profile=='giant' and row['event']=='first_failure' and row['site']==2 and i==1 else 0) for i,n in enumerate(new)),'counter_exceeds_expected')
        if row['event']=='phase':
            require(row['phase']==phase+1 and 1<=row['phase']<=8 and row['site']==row['occurrence']==0 and all(row[k] is None for k in ('count_actual','count_expected','sum_actual','sum_expected')),'phase_progression')
            phase+=1
        elif row['event']=='complete':
            require(phase==row['phase']==8 and row['site']==row['occurrence']==0 and all(row[k] is None for k in ('count_actual','count_expected','sum_actual','sum_expected')),'complete_progression')
            if expected is not None:require(new==expected,'complete_counter_inventory')
            terminal='complete'
        else:
            site=row['site']
            require(phase==row['phase'] and site in allowed[phase] and new[site-1]==row['occurrence'] and row['occurrence']>0,'failure_site_phase_occurrence')
            require(site in COUNT_SITES or row['count_actual'] is None and row['count_expected'] is None,'noncount_values')
            require(site==32 and profile=='giant' or row['sum_actual'] is None and row['sum_expected'] is None,'unexpected_sum')
            terminal='first_failure'
        rows.append(row);counts=new
    ret={'marker_status':terminal or 'incomplete','marker_sha256':sha(raw),'marker_bytes':len(raw),'last_phase':phase,'site_counts':counts,'marker_rows':rows}
    if terminal=='first_failure':
        row=rows[-1];site=row['site']
        ret['failure']={'site':site,'site_name':NAMES[site-1],'original_line':SITES[site],'phase':PHASES[row['phase']-1],'occurrence':row['occurrence'],'count_actual':row['count_actual'],'count_expected':row['count_expected'],'sum_actual':row['sum_actual'],'sum_expected':row['sum_expected']}
    return ret
def tiny_selected(case,code,stdout,stderr,markers,binary):
    require(case in TINY_CASES and re.fullmatch(r'[0-9a-f]{64}',binary),'tiny_case_identity')
    expected_site,bad_phase=TINY_CASES[case];bad=expected_site is not None;verdict='FAILED' if bad else 'ok'
    require(len(stdout)<=8192 and len(stderr)<=8192 and len(markers)<=8192,'tiny_raw_bound')
    s=stdout.decode('utf-8','strict');e=stderr.decode('utf-8','strict')
    require(code==(101 if bad else 0),'tiny_exit')
    require(re.findall(r'(?m)^running (\d+) tests?$',s)==['1'] and re.findall(r'(?m)^test ([A-Za-z0-9_:]+) \.\.\. (ok|FAILED)$',s)==[(case,verdict)],'tiny_case_row')
    require(re.findall(r'(?m)^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;',s)==[(verdict,'0' if bad else '1','1' if bad else '0','0','0','9')],'tiny_summary')
    want=[0]*33
    for site in (19,23,25,32):
        want[site-1]=1
        if site==expected_site:break
    diagnostic=parse(markers,'tiny',want)
    require(diagnostic['last_phase']==(bad_phase if bad else 8) and diagnostic['marker_status']==('first_failure' if bad else 'complete') and diagnostic['site_counts']==want,'tiny_exact_markers')
    if bad:
        row=diagnostic['marker_rows'][-1];require(row['site']==expected_site and row['occurrence']==1,'tiny_exact_failure')
        require((row['count_actual'],row['count_expected'])==((4,3) if expected_site==32 else (None,None)),'tiny_exact_numeric')
    labels=re.findall(r'(?m)assertion [^\r\n]{1,100} failed: (tiny_[a-z_]+)$',e)
    label={32:'tiny_host_count',23:'tiny_slot_null',25:'tiny_relocation_word'}.get(expected_site)
    require(e.count('panicked at')==(1 if bad else 0) and labels==([label] if bad else []),'tiny_original_assertion_panic')
    return {'case':case,'exit':code,'binary_sha256':binary,'stdout_sha256':sha(stdout),'stderr_sha256':sha(stderr),'stdout_bytes':len(stdout),'stderr_bytes':len(stderr),'diagnostic':diagnostic}
def expected_giant_counts(tests):
    # Independent count-only inspection of the already generated reference fixture.
    # Does not introduce substitute expectations or modify the original oracle.
    def kinds(p):
        rows=[x.split('\t') for x in p.read_text().splitlines()]
        require(all(len(r)==4 and r[0] in ('global','table','memory') for r in rows),'reference_shape')
        return {k:sum(r[0]==k for r in rows) for k in ('global','table','memory')}
    initial=kinds(tests/'loader.tsv')
    total={k:sum(kinds(tests/name)[k] for name in ('loader.tsv','linked.tsv','before-ctors-bindings.tsv','after-ctors-bindings.tsv')) for k in initial}
    slots=len((tests/'guest-slots.tsv').read_text().splitlines())
    require(slots==27184 and initial['global']==285 and total['global']==1140,'reference_counts')
    counts=[1]*33
    for site,n in {1:2,2:0,3:total['global'],4:total['table'],5:total['memory'],6:4,11:3,18:initial['table'],19:initial['table'],20:initial['memory'],22:slots,23:slots,24:slots}.items():counts[site-1]=n
    return counts
def official(raw,observation,expected):
    diagnostic=parse(raw,'giant',expected)
    facts=observation.get('facts',{});oracle=observation.get('oracle',{})
    accepted=observation.get('accepted') is True
    qualified=facts.get('build_verified') is True and facts.get('binary_identity')=='verified' and facts.get('format_verified') is True and facts.get('launch_attempted') is True and facts.get('guard')=='none'
    if accepted:
        require(qualified and facts.get('child_exit')==0 and oracle.get('summary')==['ok',7,0,0,0,0] and diagnostic['marker_status']=='complete','official_success_parity')
        status='original_oracle_pass_and_complete_markers'
    elif qualified and facts.get('child_exit')==101 and oracle.get('summary')==['FAILED',6,1,0,0,0] and diagnostic['marker_status']=='first_failure':
        status='original_oracle_failure_localized'
    else:status='official_not_localized'
    return {'status':status,'original_oracle_accepted':accepted,'diagnostic':diagnostic}
