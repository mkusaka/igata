import json,sys,hashlib
from pathlib import Path
from prefix_ledger import validate_prefixes
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def read(p):return json.loads(p.read_text())
def emit(prefix,x):
    s=prefix+json.dumps(x,sort_keys=True,separators=(',',':'));assert len(s.encode())<=4096;print(s,flush=True)
out=Path(sys.argv[1]); c=read(out/'experiment-completion.json'); i=read(out/'identity.json'); m=read(out/'artifact-manifest.json');r=read(out/'resource-summary.json')
assert c['status']=='actual_residual_proof_ordinary_complete_not_adopted' and c['proof_stages']==8 and c['ordinary_stages']==6 and not c['candidate_adopted'] and not c['timed']
assert c['identity_sha256']==sha(out/'identity.json') and i['candidate_tree']=='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
assert not r['failure'] and all(x['exit']==0 and x['guard'] is None for x in r['steps'])
assert all(sha(out/f)==h for f,h in m['files'].items())
assert tuple(x['stage'] for x in c['rows'])==('countdown','typed-control','countdown-failure','countdown-failure-frame','downstream-chain','memory','memory-helpers','typed-scalar')
assert c['prefix_receipts']==validate_prefixes(out,c['rows'])
raw=read(out/'proof-raw-identities.json')
for x in c['rows']:
    proof=x['stage']+'/evidence.json';assert raw[proof]['original_sha256']==x['proof_evidence_sha256'] and raw[proof]['artifact_sha256']==sha(out/'proofs'/proof)
    if x.get('ordinary_cases') is not None:
        ordinary=x['stage']+('/chain/ordinary-evidence.json' if x['stage']=='downstream-chain' else '/ordinary-evidence.json')
        assert raw[ordinary]['original_sha256']==x['ordinary_receipt_sha256'] and raw[ordinary]['artifact_sha256']==sha(out/'proofs'/ordinary)
    # Case paths are immutable evidence schema keys; print only numeric counts and digest in compact public output.
    emit('IGATA_I32_RESIDUAL_STAGE ',{'stage':x['stage'],'proof_evidence_sha256':x['proof_evidence_sha256'],'counts':[[y['verified'],y['errors'],y['exit']] for y in x['proof_result_counts']],'ordinary_cases':x.get('ordinary_cases'),'ordinary_receipt_sha256':x.get('ordinary_receipt_sha256')})
emit('IGATA_I32_RESIDUAL_COMPLETE ',{'proof_stages':8,'ordinary_stages':6,'candidate_sha256':i['candidate_sha256'],'candidate_tree':i['candidate_tree'],'completion_sha256':sha(out/'experiment-completion.json'),'artifact_manifest_sha256':sha(out/'artifact-manifest.json'),'candidate_adopted':False,'timed':False})
