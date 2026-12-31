#!/usr/bin/env python3
"""Verify bounded actual numeric retention evidence after upload; no timing/RSS assertion."""
import sys,json
from pathlib import Path
from guard import sha,MAX_ARTIFACT,OOM_KEYS,oom_unchanged
from retention_gate import require,digest,load_json,summarize_batches
from run import cells,key,verify_cells,compact,read,summarize_scopes

def verify(out):
    manifest=read(out/'artifact-manifest.json')
    actual={p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*')) if p.is_file() and p.name!='artifact-manifest.json'}
    size=sum(p.stat().st_size for p in out.rglob('*') if p.is_file() and p.name!='artifact-manifest.json')
    require(manifest['files']==actual and manifest['bytes_before_manifest']==size and size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT,'exact bounded artifact')
    final=read(out/'completion.json');identity=read(out/'identity.json')['compiler_sha256'];rows=[read(out/(key(c)+'-cell.json')) for c in cells()]
    checked=verify_cells(rows,identity)
    require(all(final[k]==v for k,v in checked.items()) and final['cells_sha256']==digest(rows) and final['identity_sha256']==sha(out/'identity.json'),'exact complete cell scope')
    for row in rows:
        if 'batch_file_sha256' not in row:continue
        path=out/(key(row['cell'])+'-batch-summary.json');summary=row['observer'];h=summary['header']
        require(sha(path)==row['batch_file_sha256'],'batch file SHA')
        batches=load_json(path);require(digest(batches)==summary['batch_digest'] and summarize_batches(batches)==summary['totals'],'exact batch numeric accounting')
        require([i for x in batches for i in range(x['first'],x['last']+1)]==list(range(h['imports'],h['funcs'])) and all(x['bodies']==x['last']-x['first']+1 for x in batches),'complete batch body ordinal cover')
    res=read(out/'resource-summary.json');initial=res['initial']
    require(not res['failure'] and not (out/'first-failure.json').exists() and final['oom_counter_guard'] is True and final['oom_counters']=={k:initial[k] for k in OOM_KEYS} and oom_unchanged(initial,res['final']),'final OOM and complete scope')
    require(all(x['guard'] is None and oom_unchanged(initial,x['initial']) and oom_unchanged(initial,x['final']) for x in res['steps']),'all child OOM guards')
    material=Path(__file__).resolve().parent;pins=read(material/'source-pins.json')
    require(sha(material/'input-pins.jsonl')==pins['input_pins_sha256'],'final input pins')
    inputrows={(x['workload'],x['scope']):x for x in (json.loads(line) for line in (material/'input-pins.jsonl').read_text().splitlines())}
    require(len(final['scopes'])==25 and final['scopes']==summarize_scopes(rows,inputrows),'exact final quantitative scope')
    for x in final['scopes']:compact('IGATA_RETENTION_CENSUS_SCOPE ',x)
    compact('IGATA_RETENTION_CENSUS_COMPLETE ',{**{k:v for k,v in final.items() if k!='scopes'},'completion_sha256':sha(out/'completion.json'),'workload_scope_count':len(final['scopes'])})
    return final
if __name__=='__main__':verify(Path(sys.argv[1]))
