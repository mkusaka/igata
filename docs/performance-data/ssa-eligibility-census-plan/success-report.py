#!/usr/bin/env python3
"""Print the complete path-free numeric census only after bounded artifact upload."""
import sys,json
from pathlib import Path
from collections import Counter
from guard import sha,MAX_ARTIFACT,OOM_KEYS,oom_unchanged
from observer_gate import require,digest,load_json
from run import cells,key,verify_cells,compact,read,summarize_workloads

def verify(out):
    manifest=read(out/'artifact-manifest.json')
    actual={p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*')) if p.is_file() and p.name!='artifact-manifest.json'}
    size=sum(p.stat().st_size for p in out.rglob('*') if p.is_file() and p.name!='artifact-manifest.json')
    require(manifest['files']==actual and manifest['bytes_before_manifest']==size and size+(out/'artifact-manifest.json').stat().st_size<=MAX_ARTIFACT,'artifact manifest')
    final=read(out/'completion.json');identity=read(out/'identity.json')['compiler_sha256'];rows=[read(out/(key(c)+'-cell.json')) for c in cells()]
    checked=verify_cells(rows,identity);require(all(final[k]==v for k,v in checked.items()) and final['cells_sha256']==digest(rows) and final['identity_sha256']==sha(out/'identity.json'),'complete exact scope')
    for row in rows:
        if 'per_body_file_sha256' not in row:continue
        body=out/(key(row['cell'])+'-per-body.json');require(sha(body)==row['per_body_file_sha256'],'body file digest')
        bodies=load_json(body);s=row['observer'];h=s['header']
        require(digest(bodies)==s['body_sha256'] and [x['id'] for x in bodies]==list(range(h['imports'],h['funcs'])),'exact body digest/range')
        counts=Counter();reasons=Counter({k:0 for k in s['rejected_regions']})
        for x in bodies:
            counts[x['status']]+=1
            if x['status']=='lowered':
                require(set(x)=={'id','status','slots','region_sha256','totals'},'body receipt fields')
                counts.update({k:v for k,v in x['totals'].items() if k!='rejected_regions'})
                reasons.update(x['totals']['rejected_regions'])
            else:require(x['status']=='validated_skipped' and set(x)=={'id','status'},'validated-only body receipt')
        require(dict(counts)==s['totals'] and dict(reasons)==s['rejected_regions'],'body count aggregate')
    resources=read(out/'resource-summary.json');initial=resources['initial']
    require(not resources['failure'] and not (out/'first-failure.json').exists(),'no partial/failed scope')
    require(final['oom_counter_guard'] is True and final['oom_counters']=={k:initial[k] for k in OOM_KEYS} and oom_unchanged(initial,resources['final']),'final OOM counter gate')
    require(all(x['guard'] is None and oom_unchanged(initial,x['initial']) and oom_unchanged(initial,x['final']) for x in resources['steps']),'all actual/guarded child OOM receipts')
    material=Path(__file__).resolve().parent;pins=read(material/'source-pins.json')
    require(sha(material/'input-pins.jsonl')==pins['input_pins_sha256'],'final numeric input pins')
    inputrows={(x['workload'],x['scope']):x for x in (json.loads(line) for line in (material/'input-pins.jsonl').read_text().splitlines())}
    require(len(final['workloads'])==10 and final['workloads']==summarize_workloads(rows,inputrows),'exact final numeric source accounting')
    for x in final['workloads']:compact('IGATA_SSA_CENSUS_SCOPE ',x)
    compact('IGATA_SSA_CENSUS_COMPLETE ',{**{k:v for k,v in final.items() if k!='workloads'},'completion_sha256':sha(out/'completion.json'),'workload_count':len(final['workloads'])})
    return final
if __name__=='__main__':verify(Path(sys.argv[1]))
