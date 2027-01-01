#!/usr/bin/env python3
"""Only a bounded structural return observation at the original site31."""
import hashlib,os,re,stat,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
QUALIFIED=ROOT/'docs/verification-evidence/duckdb-site31-tiny-qualification-v2-plan'
sys.path.insert(0,str(QUALIFIED))
import site31_gate
def require(ok,reason):
    if not ok:raise ValueError(reason)
def is_sha(v):return type(v) is str and re.fullmatch(r'[0-9a-f]{64}',v) is not None
def read_private(marker):
    require(type(marker) is Path or isinstance(marker,Path),'marker_path')
    f=os.open(marker,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    try:
        st=os.fstat(f)
        require(stat.S_ISREG(st.st_mode) and st.st_nlink==1 and 0<=st.st_size<=1024,'marker_file_shape')
        raw=os.read(f,st.st_size+1)
        require(len(raw)==st.st_size and not os.read(f,1),'marker_file_drift')
        return raw
    finally:os.close(f)
def qualify(raw,loc,observation,preexecute):
    accepted=type(observation) is dict and observation.get('accepted') is True
    base={'status':'return_binding_unavailable','original_oracle_accepted':accepted,'internal_cause_known':False,
          'boundary_return_observed':False,'focused_failure_discriminant_observed':False,
          'return_event':None,'return_count':None,'return_variant':None,
          'marker_sha256':None,'marker_bytes':None,'old_stage_marker_sha256':None}
    if type(raw) is not bytes or len(raw)>1024:
        return {**base,'status':'return_marker_invalid'}
    base.update(marker_sha256=site31_gate.sha(raw),marker_bytes=len(raw))
    try:
        new=site31_gate.parse(raw)
    except (ValueError,TypeError,UnicodeError,KeyError):
        return {**base,'status':'return_marker_invalid'}
    try:
        facts=observation['facts'];oracle=observation['oracle'];identity=observation['receipt_identities']
        d=loc['diagnostic'];counts=d['site_counts']
        require(observation['profile']=='official' and facts['build_verified'] is True
                and facts['binary_identity']=='verified' and facts['format_verified'] is True
                and facts['launch_attempted'] is True and facts['guard']=='none'
                and is_sha(facts['binary_sha256']) and facts['binary_sha256']==preexecute['test_binary_sha256']
                and type(facts['binary_bytes']) is int and facts['binary_bytes']>0 and facts['binary_bytes']==preexecute['test_binary_bytes']
                and is_sha(identity['profile_receipt_sha256']) and identity['profile_receipt_sha256']==preexecute['actual_cargo_profile_receipt_sha256'],'same_actual_binary_binding')
        require(type(counts) is list and len(counts)==33 and all(type(n) is int and 0<=n<=2**32 for n in counts)
                and is_sha(d['marker_sha256']) and type(loc['original_oracle_accepted']) is bool and loc['original_oracle_accepted'] is accepted,'old_marker_binding')
        base['old_stage_marker_sha256']=d['marker_sha256']
        if accepted:
            require(loc['status']=='original_oracle_pass_and_complete_markers' and d['marker_status']=='complete'
                    and type(facts['child_exit']) is int and facts['child_exit']==0 and oracle['summary']==['ok',7,0,0,0,0] and counts[30]==1,'old_success_binding')
            first_site=None
        else:
            require(loc['status']=='original_oracle_failure_localized' and d['marker_status']=='first_failure'
                    and type(facts['child_exit']) is int and facts['child_exit']==101 and oracle['summary']==['FAILED',6,1,0,0,0],'old_failure_binding')
            first=d['failure'];first_site=first['site']
            require(type(first_site) is int and 1<=first_site<=33 and counts[30] in (0,1),'old_failure_site')
            if first_site==31:
                require(counts[30]==1 and first['site_name']=='constructors_invoke' and first['original_line']==115
                        and first['phase']=='constructors' and first['occurrence']==1
                        and all(first[k] is None for k in ('count_actual','count_expected','sum_actual','sum_expected')),'exact_site31_failure_binding')
        if counts[30]==0:
            return {**base,'status':'site31_not_reached' if new['marker_status']=='missing' else 'return_binding_inconsistent'}
        if new['marker_status']!='returned':
            return {**base,'status':'site31_return_not_observed','entered_observed':new['marker_status']=='returned_not_observed'}
        event,count,variant=new['event'],new['count'],new['variant']
        empty=event=='returned_ok' and count==0
        if first_site==31:
            if empty:return {**base,'status':'return_binding_inconsistent','entered_observed':True}
            status='site31_returned_ok_nonempty' if event=='returned_ok' else 'site31_returned_err'
            focused=True
        else:
            if not empty:return {**base,'status':'return_binding_inconsistent','entered_observed':True}
            status='site31_returned_ok_empty'
            focused=False
        return {**base,'status':status,'entered_observed':True,'boundary_return_observed':True,
                'focused_failure_discriminant_observed':focused,'return_event':event,
                'return_count':count,'return_variant':variant}
    except (ValueError,TypeError,KeyError,IndexError):
        return {**base,'status':'return_binding_unavailable'}
def observe(marker,loc,observation,preexecute):
    try:raw=read_private(marker)
    except (ValueError,OSError,TypeError):
        raw=None
    return qualify(raw,loc,observation,preexecute)
