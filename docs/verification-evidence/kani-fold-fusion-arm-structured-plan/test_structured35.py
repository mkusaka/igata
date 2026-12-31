"""Synthetic private raw and public structured separation; no actual child."""
import json,copy
from structured35 import seal_case,seal_aggregate
from run import raw_publication_observation
from test_strict35 import example
rows=[example(mode,n) for mode in ('ordinary','kani') for n in ('positive','wrong_selector','wrong_action','wrong_metadata')]
def seal(row):
    return seal_case(*row,raw_publication_observation,())
def replace(row,raw):
    return (*row[:3],raw,row[4])
sealed={m+'/'+n:seal(row) for row in rows for m,n in [row[:2]]}
assert seal_aggregate(rows,sealed,raw_publication_observation,())['verified_case_count']==8
kp=rows[4]
unknown=replace(kp,b'Location: /example/private/source.rs\n'+kp[3])
got=seal(unknown);assert got['original_public_path_gate']=='withheld_by_unchanged_path_gate'
assert got['named_assertions'] and len(got['named_assertions'])==3 and len(got['named_covers'])==9
assert '/example/private' not in json.dumps(got)
refused=[]
def reject(name,fn,*args):
    try:fn(*args)
    except (ValueError,AssertionError,UnicodeError):refused.append(name);return
    raise AssertionError('unexpected acceptance '+name)
reject('missing cover with withheld raw',seal,replace(unknown,unknown[3].replace(b'iget index 1',b'other label')))
reject('unknown selector label',seal,replace(kp,kp[3].replace(b'bounds check',b'igata_fold_fusion_unexpected')))
reject('duplicate assertion',seal,replace(kp,kp[3].replace(b'bounds check',b'igata_fold_fusion_actual_tags')))
reject('ambiguous failed result',seal,replace(kp,kp[3].replace(b'VERIFICATION:- SUCCESSFUL',b'VERIFICATION:- FAILED\nVERIFICATION:- SUCCESSFUL')))
reject('secret marker',seal,replace(kp,b'-----BEGIN PRIVATE KEY-----\n'+kp[3]))
reject('bad UTF8',seal,replace(kp,b'\xff'+kp[3]))
reject('unexpected identity key',seal,(*kp[:4],{**kp[4],'unknown':'/example/private'}))
reject('missing structured case',seal_aggregate,rows,{k:v for k,v in sealed.items() if k!='kani/positive'},raw_publication_observation,())
mut=copy.deepcopy(sealed);mut['kani/positive']['raw_sha256']='0'*64
reject('mismatched raw hash',seal_aggregate,rows,mut,raw_publication_observation,())
mut=copy.deepcopy(sealed);mut['kani/positive']['unknown']='/example/private'
reject('extra dynamic field',seal_aggregate,rows,mut,raw_publication_observation,())
mut=copy.deepcopy(sealed);mut['kani/positive']['named_assertions']['igata_fold_fusion_actual_tags']='FAILURE'
reject('forged status map',seal_aggregate,rows,mut,raw_publication_observation,())
reject('ambiguous publication category',seal_case,*kp,lambda raw,roots:'unknown',())
print(json.dumps({'status':'synthetic_structured_only_no_actual_verifier','complete':8,'named_assertions':3,'named_covers':9,'path_withheld':True,'refusals':refused},sort_keys=True))
