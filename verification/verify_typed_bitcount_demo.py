#!/usr/bin/env python3
"""Replay actual named bitcount proof and reject tampered control receipts."""
from __future__ import annotations
import argparse,json,pathlib,tempfile,types,sys
sys.dont_write_bytecode=True
from verify_chain import digest
from verify_typed_bitcount import run
HERE=pathlib.Path(__file__).resolve().parent

def validate_controls(u,p,v):
    if u['status']!='unsupported_input' or u['compiler_invoked'] is not False or u['solver_invoked'] is not False:raise ValueError('unsupported bitcount reached generator/solver')
    bad=bytes.fromhex((HERE/'typed_bitcount_unsupported.wasm.hex').read_text());good=bytes.fromhex((HERE/'typed_bitcount.wasm.hex').read_text())
    if u['input_sha256']!=digest(bad) or p['input_sha256']!=digest(good):raise ValueError('bitcount fixture identity differs')
    if p['status']!='prepared_not_verified' or v['status']!='verified_named_typed_bitcount_artifact':raise ValueError('bitcount prepare/proof state differs')
    for key in ('input_sha256','decoded_sha256','compiler_sha256','ordinary_generated_hashes','native_tick_sha256','native_tick_tail_sha256','binding_negative_controls','functions','independent_semantics_sha256','source_export','source_artifacts','reused_source_receipt_sha256','bridge_helper_sha256'):
        if p[key]!=v[key]:raise ValueError('prepared bitcount identity differs: '+key)
    if set(v['binding_negative_controls'])!={'wrong_export_index','wrong_func_dispatch','extra_dispatcher','wrong_typed_execute_index','wrong_deduplicated_alias','wrong_count_intrinsic'}:raise ValueError('bitcount binding controls differ')
    expected=[('HighZeros',0,'i64_clz'),('LowZeros32',1,'i32_ctz'),('BitPopulation',2,'i64_popcnt'),('Leading32',3,'i32_clz'),('Population32',4,'i32_popcnt'),('Trailing64',5,'i64_ctz'),('HighZerosAlias',0,'i64_clz')]
    if [(f['export'],f['dispatcher_index'],f['canonical_op']) for f in v['functions']]!=expected:raise ValueError('bitcount alias/typed inventory differs')
    if set(v['dispatchers'])!={str(i) for i in range(6)} or set(p['dispatchers'])!=set(v['dispatchers']):raise ValueError('missing actual bitcount dispatchers')
    names={'positive','wrong_value','wrong_fuel'}
    for index,row in v['dispatchers'].items():
        pre=p['dispatchers'][index]
        if pre['results'] or any(row[key]!=pre[key] for key in ('canonical_op','actual_dispatch_sha256','candidates')):raise ValueError('bitcount prepare candidate identity differs')
        if row['canonical_op']!=expected[int(index)][2] or set(row['candidates'])!=names or len(set(row['candidates'].values()))!=3 or set(row['results'])!=names:raise ValueError('bitcount positive/mutant inventory differs')
        pos=row['results']['positive']
        if pos['exit']!=0 or pos['errors']!=0 or pos['diagnostics'] or pos['expected_diagnostic'] is not None or pos['verified']<31:raise ValueError('bitcount positive solver failed')
        for n,hint in [('wrong_value','partial_slots(entry,x@)'),('wrong_fuel','rt.limits.fuel==entry_fuel-2')]:
            neg=row['results'][n];kind='invariant not satisfied at end of loop body'
            if neg['exit']!=1 or neg['errors']!=1 or neg['verified']!=pos['verified']-1 or neg['diagnostics']!=[kind] or neg['expected_diagnostic']!=[kind,hint,1]:raise ValueError('bitcount intended negative solver failed')
    source=v['source_export']
    if source['exit']!=0 or source['errors']!=0 or source['verified']<164 or set(v['source_artifacts'])!={'typed_control_spec.vir','libtyped_control_spec.rlib'}:raise ValueError('bitcount source proof export incomplete')

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('igata-bin','verus','source-proof','output'):p.add_argument('--'+arg,type=pathlib.Path,required=True)
    p.add_argument('--timeout',type=int,default=180);p.add_argument('--min-free-bytes',type=int,default=0);p.add_argument('--pause-file',type=pathlib.Path);a=p.parse_args()
    for key in ('igata_bin','verus','source_proof','output','pause_file'):
        if getattr(a,key) is not None:setattr(a,key,getattr(a,key).resolve())
    if a.output.exists():raise ValueError('output exists')
    with tempfile.TemporaryDirectory(dir=a.output.parent,prefix='igata-typed-bitcount-demo-') as t:
        t=pathlib.Path(t);good=t/'good.wasm';bad=t/'bad.wasm';good.write_bytes(bytes.fromhex((HERE/'typed_bitcount.wasm.hex').read_text()));bad.write_bytes(bytes.fromhex((HERE/'typed_bitcount_unsupported.wasm.hex').read_text()))
        def trial(inp,out,prepare):return types.SimpleNamespace(**{**vars(a),'input_wasm':inp,'output':out,'prepare_only':prepare})
        unsupported=t/'unsupported';prepared=t/'prepared'
        if run(trial(bad,unsupported,True))!=2 or (unsupported/'guest').exists():raise RuntimeError('unsupported input not rejected before generator')
        if run(trial(good,prepared,True))!=0:raise RuntimeError('prepare-only failed')
        if run(trial(good,a.output,False))!=0:raise RuntimeError('named bitcount actual proof failed')
        u=(unsupported/'unsupported.json').read_bytes();pre=(prepared/'evidence.json').read_bytes();v=(a.output/'evidence.json').read_bytes()
        validate_controls(json.loads(u),json.loads(pre),json.loads(v));(a.output/'unsupported-control.json').write_bytes(u);(a.output/'preparation-control.json').write_bytes(pre)
        print('actual named bitcount: exact prepare identity, unsupported-before-compile, six canonical targets, one alias and twelve intended proof rejections verified')
if __name__=='__main__':main()
