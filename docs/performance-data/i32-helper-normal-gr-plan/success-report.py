import sys,json
from pathlib import Path
from guard import sha
from gr_gate import check_generation,check_runtime,check_ordinary,check_filtered
def read(p):return json.loads(p.read_text())
def emit(prefix,obj):
    s=prefix+json.dumps(obj,sort_keys=True,separators=(',',':'));assert len(s.encode())<=4096;print(s,flush=True)
def main():
    out=Path(sys.argv[1]);m=Path(sys.argv[2]);c=read(out/'GR-completion.json');r=read(out/'resource-summary.json');manifest=read(out/'artifact-manifest.json');i=read(out/'identity.json')
    assert c['status']=='actual_normal_GR_complete_not_adopted' and c['identity_sha256']==sha(out/'identity.json') and c['candidate_adopted'] is False
    assert c['identity']==i['compiler_sha256'] and i['candidate_tree']=='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
    assert not r['failure'] and all(x['exit']==0 and x['guard'] is None for x in r['steps'])
    assert all(sha(out/f)==h for f,h in manifest['files'].items())
    pins={(x['workload'],x['scope']):x for x in (json.loads(l) for l in (m/'input-pins.jsonl').read_text().splitlines())}
    gens=[]
    for s in (20270108,20270109):
        g=check_generation(out/str(s),s,pins,c['identity']);assert g==read(out/str(s)/'strict-gate.json');gens.append(g)
        for x in g['cells']:emit('IGATA_I32_GR_GENERATION ',{'seed':s,**x})
    runtime=check_runtime(out/'runtime',c['identity']);assert runtime==read(out/'runtime-gate.json')
    ordinary=check_ordinary(out/'ordinary',c['identity']);assert ordinary==c['ordinary']
    filtered=check_filtered(out/'filtered',c['identity'],pins);assert filtered==c['filtered']
    assert c['initial_all_full_medians_both_windows']==all(x['initial_all_full_medians'] for x in gens) and c['long_all_full_medians_both_windows']==all(x['long_all_full_medians'] for x in gens) and c['generation_paired_time_gate_both_windows']==all(x['time_gate_all'] for x in gens)
    assert c['runtime_build_gate']==runtime['all_build_gate'] and c['runtime_regression_gate']==runtime['all_runtime_gate']
    for x in runtime['build_ratios']:emit('IGATA_I32_GR_BUILD ',x)
    for x in runtime['runtime_ratios']:emit('IGATA_I32_GR_RUNTIME ',x)
    for x in runtime['external_runtime']:emit('IGATA_I32_GR_EXTERNAL ',x)
    for x in runtime['startup']:emit('IGATA_I32_GR_STARTUP ',x)
    emit('IGATA_I32_GR_COMPLETE ',{**c,'completion_sha256':sha(out/'GR-completion.json'),'artifact_manifest_sha256':sha(out/'artifact-manifest.json')})
if __name__=='__main__':main()
