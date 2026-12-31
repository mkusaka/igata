"""Structured-only sealed attestation over original private process bytes."""
from collections import Counter
import hashlib,re
import strict35 as s
def require(ok,msg):
    if not ok:raise ValueError(msg)
def seal_case(mode,name,code,raw,identity,raw_gate,roots):
    require(type(raw) is bytes and 0<len(raw)<=8*1024**2,'bounded complete raw bytes')
    base=s.parse_case(mode,name,code,raw,identity)
    expected_keys={'candidate_source_sha256','exit','failed_property','raw_sha256'}
    expected_keys|=({'properties','covers_satisfied'} if mode=='kani' else {'mode','cases_completed','test_artifact_sha256'})
    require(set(base)==expected_keys and base['raw_sha256']==hashlib.sha256(raw).hexdigest() and base['candidate_source_sha256']==s.MATERIAL[name] and base['exit']==code and base['failed_property']==s.EXPECT[name],'strict result identity/schema')
    common={'source_before_sha256','source_after_sha256','manifest_before_sha256','manifest_after_sha256','lock_before_sha256','lock_after_sha256','cwd_is_candidate'}
    require(set(identity)==common|({'harness_is_candidate','target_is_case_bound'} if mode=='kani' else {'package_id_is_candidate','test_artifact_fresh','test_artifact_sha256'}),'unexpected identity field')
    text=s.ANSI.sub('',raw.decode('utf-8','strict'))
    require(not re.search(r'-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----',text),'unexpected private-key marker')
    result={'schema':2,'mode':mode,'case':name,'exit':code,'candidate_source_sha256':base['candidate_source_sha256'],'manifest_sha256':s.MANIFEST,'lock_sha256':s.LOCK,'raw_sha256':base['raw_sha256'],'raw_bytes':len(raw),'failed_property':base['failed_property'],'raw_publication':'not_published_structured_scope','identity_verified':True}
    if mode=='ordinary':
        require(base['mode']=='ordinary_finite_wiring' and base['cases_completed']==(270 if name=='positive' else None) and re.fullmatch('[0-9a-f]{64}',base['test_artifact_sha256']),'ordinary exact result')
        result.update(cases_completed=base['cases_completed'],test_artifact_sha256=base['test_artifact_sha256'])
    else:
        headers=list(s.HEAD.finditer(text));rows=[]
        for i,h in enumerate(headers):
            body=text[h.end():headers[i+1].start() if i+1<len(headers) else len(text)]
            status=s.required_unique(r'^[ \t]*- Status:[ \t]*([A-Z_]+)[ \t]*\r?$',body,'observed status')
            desc=s.required_unique(r'^[ \t]*- Description:[ \t]*([^\r\n]+)\r?$',body,'observed description').strip()
            rows.append((status,desc))
        counts=Counter(status for status,_ in rows)
        names=[s.TAG,s.META,s.OUT]
        attrs={label:[status for status,desc in rows if s.exact_label(label,desc)] for label in names}
        covers={label:[status for status,desc in rows if s.exact_label(label,desc)] for label in s.COVERS}
        require(base['properties']==len(rows)==sum(counts.values()) and set(counts)<={'SUCCESS','FAILURE','UNREACHABLE','SATISFIED'},'observed property count/status inventory')
        require(attrs=={label:['FAILURE' if label==s.EXPECT[name] else 'SUCCESS'] for label in names},'exact observed named assertions')
        require(covers=={label:['SATISFIED'] for label in s.COVERS} and base['covers_satisfied']==list(s.COVERS) and counts['SATISFIED']==9 and counts['FAILURE']==(0 if name=='positive' else 1),'exact observed named covers and failures')
        require(all(not (desc.strip('"').startswith('igata_fold_fusion_') and not any(s.exact_label(label,desc) for label in names)) for _,desc in rows),'unexpected additional selector assertion label')
        result.update(properties=len(rows),status_histogram={k:counts[k] for k in ('SUCCESS','FAILURE','UNREACHABLE','SATISFIED')},named_assertions={k:v[0] for k,v in attrs.items()},named_covers={k:v[0] for k,v in covers.items()})
    classification=raw_gate(raw,roots)
    require(classification in ('allowed_but_raw_not_published','withheld_by_unchanged_path_gate'),'invalid path publication classification')
    result['original_public_path_gate']=classification
    return result
def seal_aggregate(rows,cases,raw_gate,roots):
    old=s.aggregate(rows)
    require(set(cases)==set(old['cases']) and len(cases)==8,'complete sealed case inventory')
    for mode,name,code,raw,identity in rows:
        key=mode+'/'+name;value=cases[key];o=old['cases'][key]
        require(value==seal_case(mode,name,code,raw,identity,raw_gate,roots),'sealed public envelope exact re-derivation')
        require(value['raw_sha256']==o['raw_sha256'] and value['candidate_source_sha256']==o['candidate_source_sha256'] and value['exit']==o['exit'] and value['raw_publication']=='not_published_structured_scope' and value['identity_verified'] is True,'structured and strict aggregate agree')
    return {'schema':2,'verified_case_count':8,'ordinary_positive_wiring_count':270,'scope':'Hosted verifier structured attestation of pinned four-row selector, not full raw replay or whole compiler','cases':cases,'full_public_raw_replay':False}
