#!/usr/bin/env python3
"""Only a completed diagnostic's compact observations; no execution or adoption."""
import hashlib,json,math,sys
from pathlib import Path

SCOPES=('full-module','entry-filtered')
POLICIES=('baseline','reserve')
MAP_PHASES=('after_input_read','before_lower_all','after_lower_all','after_commit')
MAP_FIELDS=('self_executable_mapping_count','self_executable_mapping_rss_kib','other_inode_mapping_rss_kib','inode_zero_mapping_rss_kib','sample_elapsed_ns')
DURATIONS=('after_input_decode-minus-after_input_read','after_module_parse-minus-after_input_decode','after_private_validation-minus-after_module_parse','after_metadata-minus-after_private_validation','after_plan-minus-before_plan','before_lower_all-minus-after_plan','after_lower_all-minus-before_lower_all')
PREFIX='IGATA_DIAGNOSTIC_SUCCESS_SUMMARY '

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def read(root,name):return json.loads((root/name).read_text())
def jsonl(root,name):return [json.loads(line) for line in (root/name).read_text().splitlines()]
def number(n):
    assert type(n) in (float,int) and math.isfinite(n);return n
def dist(d):return [number(d[k]) for k in ('min','median','max')]
def med(d):return number(d['median'])
def digest(value):
    assert isinstance(value,str) and len(value)==64 and all(c in '0123456789abcdef' for c in value);return value

def complete(c,main):
    assert c['runs']==(32 if main else 4) and c['pairs']==(16 if main else 2) and c['reference_trees']==2
    assert c['sample_exclusions']==0 and c['all_tree_matches'] is True and c['all_append_used_bytes_matches'] is True
    assert c['official_performance'] is False and c['separate_smaps_observation'] is not main
    assert c['raw_events']>0

def make_summary(root):
    # Validate the complete preserved artifact before summarizing any value.
    manifest=read(root,'artifact-manifest.json')
    assert manifest['includes_compiler_or_generated_source'] is False
    actual={p.relative_to(root).as_posix():p for p in root.rglob('*') if p.is_file() and p.name!='artifact-manifest.json'}
    assert set(actual)==set(manifest['files'])
    assert all(not p.is_symlink() and sha(p)==digest(manifest['files'][n]) for n,p in actual.items())
    assert sum(p.stat().st_size for p in actual.values())==manifest['bytes_before_manifest']
    assert sum(p.stat().st_size for p in actual.values())+(root/'artifact-manifest.json').stat().st_size<=8*1024**2
    final=read(root,'diagnostic-completion.json');phase=read(root,'phase/completion.json');mapping=read(root,'mapping-only/completion.json')
    complete(phase,True);complete(mapping,False)
    assert final['primary_phase_diagnostics']==phase and final['separate_mapping_observations']==mapping
    assert final['official_performance'] is False and final['candidate_adopted'] is False
    identity=read(root,'identity.json');assert final['identity_sha256']==sha(root/'identity.json')
    a=read(root,'reference-build.json');b=read(root,'probe-build.json');resource=read(root,'resource-summary.json')
    assert resource['failure'] is None and resource['official_performance'] is False and resource['candidate_adopted'] is False
    assert resource['min_free_bytes']==42*1024**3//10 and resource['min_ram_bytes']==4*1024**3 and resource['max_growth_bytes']==768*1024**2 and resource['max_target_bytes']==256*1024**2
    assert all(step['exit']==0 and step['guard'] is None for step in resource['steps'])
    for name in ('reference','probe'):
        matching=[step for step in resource['steps'] if step['name']==name];assert len(matching)==1
        assert 0<matching[0]['target_final_stable_bytes']<=256*1024**2 and matching[0]['target_disk_bytes_max']<=256*1024**2
    assert a['exit']==b['exit']==0 and a['actual_root_compiled'] is True and b['actual_root_compiled'] is True and a['flags']==b['flags']
    assert a['binary_sha256']==identity['reference_sha256'] and b['binary_sha256']==identity['probe_sha256'] and a['binary_sha256']!=b['binary_sha256']
    assert a['commit']==identity['baseline_commit'] and a['tree']==identity['baseline_tree'] and b['commit']==identity['probe_commit'] and b['tree']==identity['probe_tree']
    assert a['source_lock_sha256']==b['source_lock_sha256']==identity['lock_sha256']
    rows=[];pairs_out=[];map_out=[]
    phase_summary=read(root,'phase/summary.json');pair_rows=read(root,'phase/pairs.json');main_runs=jsonl(root,'phase/runs.jsonl');map_runs=jsonl(root,'mapping-only/runs.jsonl')
    assert len(phase_summary)==4 and len(pair_rows)==16 and len(main_runs)==32 and len(map_runs)==4
    for name,runs,is_main in [('phase',main_runs,True),('mapping-only',map_runs,False)]:
        references={r['scope']:{k:r[k] for k in ('sha256','bytes','files')} for r in jsonl(root,name+'/reference-trees.jsonl')};assert tuple(sorted(references))==tuple(sorted(SCOPES))
        for row in runs:
            assert row['equal_reference_tree'] is True and row['tree']==references[row['scope']]
            obs=row['separate_mapping_observations'];assert (not obs) if is_main else (set(obs)==set(MAP_PHASES))
        fields={(r['scope'],r['policy'],r['round']) for r in runs};assert fields=={(s,p,i) for s in SCOPES for p in POLICIES for i in (range(1,9) if is_main else [1])}
        assert sum(r['event_count'] for r in runs)==(phase if is_main else mapping)['raw_events']
    for s,scope in enumerate(SCOPES):
        for p,policy in enumerate(POLICIES):
            matches=[r for r in phase_summary if r['scope']==scope and r['policy']==policy];assert len(matches)==1;r=matches[0];pre=r['phase_metrics']['before_lower_all']
            rows.append([s,p,med(r['append']['calls']),med(r['append']['final_len']),dist(r['append']['final_capacity']),dist(r['retained_code_capacity_peak']),dist(r['diagnostic_wait4_peak_kib']),dist(r['diagnostic_wait4_elapsed_ns']),med(r['max_rss_file_kib']),med(r['max_rss_anon_kib']),[med(pre[k]) for k in ('vm_rss_kib','vm_hwm_kib','rss_anon_kib','rss_file_kib')],[med(r['approximate_phase_durations_ns'][k]) for k in DURATIONS],number(r['sampled_hwm_decrease_count'])])
        pairs=sorted((r for r in pair_rows if r['scope']==scope),key=lambda r:r['round']);assert [r['round'] for r in pairs]==list(range(1,9))
        pairs_out.append([s,[number(r['append_capacity_saved_bytes']) for r in pairs],[number(r['retained_peak_capacity_saved_bytes']) for r in pairs],[round(number(r['rss_ratio']),6) for r in pairs],[round(number(r['time_ratio']),6) for r in pairs]])
        for p,policy in enumerate(POLICIES):
            matches=[r for r in map_runs if r['scope']==scope and r['policy']==policy];assert len(matches)==1
            obs=matches[0]['separate_mapping_observations'];samples=[]
            for phase_name in MAP_PHASES:
                o=obs[phase_name];assert o['available'] is True and o['self_executable_mapping_count']>0 and o['sample_elapsed_ns']>0
                assert o['total_mapping_rss_kib']==sum(o[k] for k in MAP_FIELDS[1:4]);samples.append([number(o[k]) for k in MAP_FIELDS])
            map_out.append([s,p,samples])
    return {'kind':'diagnostic_only_not_official_not_adopted','counts':[32,16,2,4,2,2,phase['raw_events'],mapping['raw_events']],
        'count_fields':['phase_runs','phase_pairs','phase_refs','smaps_runs','smaps_pairs','smaps_refs','phase_events','smaps_events'],
        'identity':[digest(identity[k]) for k in ('baseline_tree','probe_tree','reference_sha256','probe_sha256','lock_sha256')],
        'identity_fields':['base_tree','probe_tree','reference_exe_sha','probe_exe_sha','lock_sha'],
        'scopes':SCOPES,'policies':POLICIES,'phase_fields':['scope','policy','calls_med','append_used_B_med','append_cap_B[min,med,max]','retained_cap_B[min,med,max]','wait4_peak_KiB[min,med,max]','wait4_ns[min,med,max]','file_KiB_med','anon_KiB_med','prelower[RSS,HWM,anon,file]_KiB_med','approx_phase_ns_med','HWM_decreases'],
        'phase_duration_fields':['decode_after_read','parse_after_decode','private_after_parse','metadata_after_private','plan','inline_pre_lower','lower_all'],'phase_rows':rows,'pair_fields':['scope','append_capacity_saved_bytes','retained_capacity_saved_bytes','diagnostic_RSS_ratio_display','diagnostic_time_ratio_display'],'pair_rows':pairs_out,
        'mapping_phase_order':MAP_PHASES,'mapping_fields':['own_exe_maps','own_exe_RSS_KiB','other_inode_RSS_KiB','inode_zero_RSS_KiB','sample_ns'],'mapping_row_fields':['scope','policy','phase_samples'],'mapping_rows':map_out,'all_tree_matches':True,'all_append_used_bytes_matches':True,'sample_exclusions':0}

def main():
    assert len(sys.argv)==2
    try:
        data=make_summary(Path(sys.argv[1]));line=PREFIX+json.dumps(data,sort_keys=True,separators=(',',':'),allow_nan=False)
        assert len(line.encode())<=4096
        print(line,flush=True)
    except Exception as exc:
        # No private path, raw traceback, partially successful metric or false pass.
        print('IGATA_DIAGNOSTIC_SUCCESS_SUMMARY_UNAVAILABLE '+type(exc).__name__,flush=True);sys.exit(1)
if __name__=='__main__':main()
