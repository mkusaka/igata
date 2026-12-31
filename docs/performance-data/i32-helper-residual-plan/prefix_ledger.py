"""Immutable postprocessing receipts, no proof or ordinary gate changes."""
import copy,json,re
from guard import put,sha
NAMES=('countdown','typed-control','countdown-failure','countdown-failure-frame','downstream-chain','memory','memory-helpers','typed-scalar')
ORDINARY=('countdown','typed-control','downstream-chain','memory','memory-helpers','typed-scalar')
PROOF_KEYS={'stage','proof_evidence_sha256','proof_result_counts','original_stage_runner_exit'}
ORDINARY_KEYS={'ordinary_receipt_sha256','ordinary_cases','original_ordinary_runner_exit'}
STEPS=tuple((s,p) for s in NAMES for p in (('proof','ordinary') if s in ORDINARY else ('proof',)))
def valid_sha(x):return isinstance(x,str) and re.fullmatch('[0-9a-f]{64}',x) is not None
def proof_row(row):
    assert set(row)>=PROOF_KEYS and row['original_stage_runner_exit']==0 and valid_sha(row['proof_evidence_sha256'])
    assert row['proof_result_counts'] and all(type(x[k]) is int and x[k]>=0 for x in row['proof_result_counts'] for k in ('verified','errors','exit'))
    assert all(x['exit'] in (0,1) and (x['errors']==0)==(x['exit']==0) for x in row['proof_result_counts'])
def full_row(row):
    proof_row(row)
    if row['stage'] in ORDINARY:
        assert set(row)==PROOF_KEYS|ORDINARY_KEYS and row['original_ordinary_runner_exit']==0
        assert type(row['ordinary_cases']) is int and row['ordinary_cases']>0 and valid_sha(row['ordinary_receipt_sha256'])
    else:assert set(row)==PROOF_KEYS
def filename(i,stage,phase):return f'prefix-{i:02d}-{stage}-{phase}.json'
def validate_snapshot(i,stage,phase,rows):
    assert 1<=i<=len(STEPS) and STEPS[i-1]==(stage,phase)
    upto=NAMES.index(stage)+1
    assert tuple(r['stage'] for r in rows)==NAMES[:upto]
    for row in rows[:-1]:full_row(row)
    if phase=='proof':
        proof_row(rows[-1]);assert set(rows[-1])==PROOF_KEYS
    else:full_row(rows[-1])
def record_prefix(out,stage,phase,rows):
    i=STEPS.index((stage,phase))+1
    validate_snapshot(i,stage,phase,rows)
    existing={p.name for p in out.glob('prefix-*.json')}
    expected={filename(k,s,p) for k,(s,p) in enumerate(STEPS[:i-1],1)}
    assert existing==expected,'missing/duplicate/out-of-order prior ledger receipt'
    put(out/filename(i,stage,phase),{'sequence':i,'stage':stage,'phase':phase,'rows':rows})
def validate_prefixes(out,rows):
    assert tuple(r['stage'] for r in rows)==NAMES and tuple(r['stage'] for r in rows if ORDINARY_KEYS<=set(r))==ORDINARY
    for row in rows:full_row(row)
    expected={filename(i,s,p) for i,(s,p) in enumerate(STEPS,1)}
    assert {p.name for p in out.glob('prefix-*.json')}==expected,'missing/duplicate/unexpected ledger receipt'
    digests={}
    for i,(stage,phase) in enumerate(STEPS,1):
        name=filename(i,stage,phase);f=out/name
        assert f.is_file() and not f.is_symlink()
        record=json.loads(f.read_text())
        assert set(record)=={'sequence','stage','phase','rows'} and (record['sequence'],record['stage'],record['phase'])==(i,stage,phase)
        validate_snapshot(i,stage,phase,record['rows'])
        exp=copy.deepcopy(rows[:NAMES.index(stage)+1])
        if phase=='proof':
            for key in ORDINARY_KEYS:exp[-1].pop(key,None)
        assert record['rows']==exp,'prefix receipt differs from actual final rows'
        digests[name]=sha(f)
    return digests
