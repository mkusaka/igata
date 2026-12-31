"""Synthetic strict parser branch localization only: no actual verifier or raw publication."""
import json,sys
from pathlib import Path
r=Path(sys.argv[1]).resolve();sys.path.insert(0,str(r/'docs/verification-evidence/kani-fold-fusion-arm-structured-plan'))
import strict35 as s
from test_strict35 import example
import diagnostic as d
def rejection(phase,row):
    try:s.parse_case(*row)
    except (ValueError,AssertionError,UnicodeError) as exc:
        return d.diagnose(phase,exc,row[3])
    raise AssertionError('unexpected accepted synthetic negative')
kp=example('kani','positive');raw=kp[3]+b'\n ** 9 of 9 cover properties satisfied\n'
actual=d.counts(raw);assert actual['headers']==14 and actual['sequential_indices'] and actual['cover_summary_observation']=={'count_capped':1,'numerator':9,'denominator':9}
assert sum(actual['status_histogram'].values())==14
for n in (s.TAG,s.META,s.OUT):assert actual['exact_named_hits'][n]['success']==1
for n in s.COVERS:assert actual['exact_named_hits'][n]['satisfied']==1
cases=[
 ('strict_headers',b'Check 14:',b'Check malformed:', 'missing_or_malformed'),
 ('strict_status',b'UNREACHABLE',b'UNKNOWN', 'unrecognized'),
 ('strict_assertions',s.TAG.encode(),b'not a selector label','missing_duplicate_or_inactive'),
 ('strict_covers',b'iget index 1',b'missing label','missing_duplicate_or_unsatisfied'),
 ('strict_verdict',b'VERIFICATION:- SUCCESSFUL',b'VERIFICATION:- FAILED','missing_duplicate_or_conflicting'),
]
for phase,a,b,reason in cases:
    row=(*kp[:3],kp[3].replace(a,b),kp[4])
    info=rejection(phase,row)
    assert info['sealed'] is False and info['reason']==reason
for phase,exc,reason in [
 ('metadata_shape',json.JSONDecodeError('private arbitrary text','/example/private',0),'invalid_json'),
 ('metadata_graph_identity',AssertionError('untrusted location /example/private'),'assertion_gate'),
 ('material_identity',ValueError('wrong case material source/after'),'immutable_identity_mismatch'),
 ('identity_schema',ValueError('unexpected identity field'),'unexpected_field'),
 ('structured_counts',ValueError('observed property count/status inventory'),'count_or_status'),
 ('path_policy',ValueError('invalid path publication classification'),'unknown_path_classification'),
 ('aggregate',ValueError('complete sealed case inventory'),'missing_or_extra_case')]:
    out=d.diagnose(phase,exc,b'foreign location /example/private')
    assert out['sealed'] is False and out['reason']==reason and '/example/private' not in json.dumps(out)
out=d.diagnose('strict_other',ValueError('unknown raw string /example/private'),b'\xff')
assert out['reason']=='unclassified_value_error' and out['private_raw_observation']['decode']=='invalid_utf8'
print(json.dumps({'status':'synthetic_diagnostic_projection_not_actual_kani','positive_observation_only':1,'strict_actual_synthetic_parser_refusals':len(cases),'synthetic_substage_exception_refusals':7,'unknown_no_disclosure':1,'no_new_acceptance':True},sort_keys=True))
