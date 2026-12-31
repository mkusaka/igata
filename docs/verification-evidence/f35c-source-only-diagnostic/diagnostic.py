"""F35C bounded source-only diagnostic projection; cannot accept a proof."""
import hashlib,re
import strict35 as strict
PHASES=('metadata_shape','metadata_graph_identity','material_identity','strict_headers','strict_status','strict_assertions','strict_covers','strict_verdict','strict_other','structured_counts','identity_schema','path_policy','aggregate')
FIXED={
 'missing or malformed property headers':('strict_headers','missing_or_malformed'),
 'duplicate property index':('strict_headers','duplicate'),
 'missing/duplicate property status':('strict_status','missing_or_duplicate'),
 'missing/duplicate property description':('strict_status','missing_or_duplicate'),
 'unaccepted property status':('strict_status','unrecognized'),
 'summary missing/duplicated/contradictory':('strict_verdict','missing_duplicate_or_conflicting'),
 'unexpected process exit':('strict_verdict','unexpected_exit'),
 'unexpected cover or failure':('strict_covers','unexpected_cover_or_failure'),
 'tool error':('strict_other','tool_error'),
 'observed property count/status inventory':('structured_counts','count_or_status'),
 'exact observed named assertions':('structured_counts','named_assertion_mismatch'),
 'exact observed named covers and failures':('structured_counts','named_cover_mismatch'),
 'unexpected additional selector assertion label':('structured_counts','unexpected_label'),
 'unexpected identity field':('identity_schema','unexpected_field'),
 'strict result identity/schema':('identity_schema','identity_or_schema'),
 'unexpected private-key marker':('path_policy','unexpected_secret_marker'),
 'invalid path publication classification':('path_policy','unknown_path_classification'),
 'complete sealed case inventory':('aggregate','missing_or_extra_case'),
 'sealed public envelope exact re-derivation':('aggregate','envelope_mismatch'),
 'structured and strict aggregate agree':('aggregate','strict_against_seal_mismatch'),
}
for label in (strict.TAG,strict.META,strict.OUT):
    FIXED['named assertion absent, duplicated, or inactive: '+label]=('strict_assertions','missing_duplicate_or_inactive')
for label in strict.COVERS:
    FIXED['named cover absent, duplicated, or not satisfied: '+label]=('strict_covers','missing_duplicate_or_unsatisfied')
for key in ('source','manifest','lock'):
    for when in ('before','after'):
        FIXED['wrong case material '+key+'/'+when]=('material_identity','immutable_identity_mismatch')
def require(c):
    if not c:raise ValueError('diagnostic precondition')
def cap(n):return min(n,2)
def classify(phase,exc):
    require(phase in PHASES)
    if type(exc).__name__=='ValueError':
        # Match only an exact internal fixed message. Never emit the message.
        p,r=FIXED.get(str(exc),(phase,'unclassified_value_error'))
    elif type(exc).__name__=='JSONDecodeError':p,r=phase,'invalid_json'
    elif type(exc).__name__=='UnicodeDecodeError':p,r=phase,'invalid_utf8'
    elif type(exc).__name__=='AssertionError':p,r=phase,'assertion_gate'
    else:p,r=phase,'other_exception'
    return {'observed_substage':phase,'diagnostic_phase':p,'reason':r}
def counts(raw):
    require(type(raw) is bytes and 0<len(raw)<=8*1024**2)
    try:t=strict.ANSI.sub('',raw.decode('utf-8','strict'))
    except UnicodeDecodeError:return {'raw_sha256':hashlib.sha256(raw).hexdigest(),'raw_bytes':len(raw),'decode':'invalid_utf8'}
    headers=list(strict.HEAD.finditer(t));ids=[x.group(1) for x in headers]
    statuses={k:0 for k in ('SUCCESS','FAILURE','UNREACHABLE','SATISFIED','other','missing_or_duplicate')}
    labels=(strict.TAG,strict.META,strict.OUT)+strict.COVERS
    named={n:{'hits':0,'success':0,'failure':0,'unreachable':0,'satisfied':0,'other':0} for n in labels}
    bad_desc=0
    for i,h in enumerate(headers):
        block=t[h.end():headers[i+1].start() if i+1<len(headers) else len(t)]
        st=re.findall(r'(?m)^[ \t]*- Status:[ \t]*([A-Z_]+)[ \t]*\r?$',block)
        desc=re.findall(r'(?m)^[ \t]*- Description:[ \t]*([^\r\n]+)\r?$',block)
        status=st[0] if len(st)==1 else 'missing_or_duplicate'
        statuses[status if status in statuses else 'other']+=1
        if len(desc)!=1:bad_desc+=1;continue
        for n in labels:
            if strict.exact_label(n,desc[0].strip()):
                named[n]['hits']+=1
                k=status.lower() if status.lower() in named[n] else 'other'
                named[n][k]+=1
    cover=re.findall(r'(?m)^[ \t]*\*\* (\d+) of (\d+) cover properties satisfied[ \t]*\r?$',t)
    # A separately observed diagnostic only; no new acceptance predicate.
    cover_summary={'count_capped':cap(len(cover)),'numerator':int(cover[0][0]) if len(cover)==1 and len(cover[0][0])<=8 else None,'denominator':int(cover[0][1]) if len(cover)==1 and len(cover[0][1])<=8 else None}
    verdicts={x:cap(len(re.findall(r'(?m)^[ \t]*VERIFICATION:- '+x+r'[ \t]*\r?$',t))) for x in ('SUCCESSFUL','FAILED')}
    return {'raw_sha256':hashlib.sha256(raw).hexdigest(),'raw_bytes':len(raw),'decode':'valid_utf8','headers':len(headers),'unique_indices':len(set(ids)),'sequential_indices':ids==[str(i) for i in range(1,len(ids)+1)],'status_histogram':statuses,'malformed_description_blocks':bad_desc,'exact_named_hits':{n:{k:cap(v) for k,v in x.items()} for n,x in named.items()},'cover_summary_observation':cover_summary,'verdict_counts_capped':verdicts}
def diagnose(phase,exc,raw=None):
    result={'status':'unaccepted_diagnostic_only','sealed':False,**classify(phase,exc)}
    if raw is not None:result['private_raw_observation']=counts(raw)
    return result
