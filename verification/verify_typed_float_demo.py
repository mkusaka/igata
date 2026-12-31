#!/usr/bin/env python3
"""Replay actual named float proof and independently check control receipts."""
from __future__ import annotations
import argparse
import hashlib
import json
import pathlib
import tempfile
import types
import sys
sys.dont_write_bytecode=True
from verify_chain import HERE
from verify_typed_float import run
from verify_float_reinterpret import source_expected

def sha(data):
    return hashlib.sha256(data).hexdigest()

def validate_controls(u,p,v):
    if u['status']!='unsupported_input' or u['compiler_invoked'] is not False or u['solver_invoked'] is not False:
        raise ValueError('unsupported float input reached verification')
    bad=bytes.fromhex((HERE/'typed_float_unsupported.wasm.hex').read_text())
    good=bytes.fromhex((HERE/'typed_float_reinterpret.wasm.hex').read_text())
    if u['input_sha256']!=sha(bad) or p['input_sha256']!=sha(good):
        raise ValueError('fixture identity differs')
    if p['status']!='prepared_not_verified' or v['status']!='verified_named_typed_float_reinterpret_artifact':
        raise ValueError('float proof/prepare state differs')
    for key in ('input_sha256','decoded_sha256','compiler_sha256','ordinary_generated_hashes',
                'native_tick_sha256','native_tick_tail_sha256','binding_negative_controls','functions'):
        if p[key]!=v[key]: raise ValueError('prepared identity differs: '+key)
    if set(v['binding_negative_controls'])!={'wrong_export_index','wrong_func_dispatch','extra_dispatcher',
                                            'wrong_typed_execute_index','wrong_deduplicated_alias'}:
        raise ValueError('mapping control inventory differs')
    names=[('ReadPayload',0,'f32_to_i32'),('RebuildFloat',1,'i32_to_f32'),
           ('ReadDouble',2,'f64_to_i64'),('RebuildDouble',3,'i64_to_f64'),('PayloadAlias',0,'f32_to_i32')]
    if [(f['export'],f['dispatcher_index'],f['canonical_op']) for f in v['functions']]!=names:
        raise ValueError('unexpected alias/typed operation inventory')
    if set(v['dispatchers'])!={'0','1','2','3'} or set(p['dispatchers'])!=set(v['dispatchers']):
        raise ValueError('incomplete dispatcher inventory')
    required={'positive','wrong_value','wrong_fuel'}
    for key,record in v['dispatchers'].items():
        pre=p['dispatchers'][key]
        if pre['results'] or any(record[k]!=pre[k] for k in ('canonical_op','actual_dispatch_sha256','candidates')):
            raise ValueError('prepared candidate differs')
        if record['canonical_op']!=names[int(key)][2] or set(record['candidates'])!=required or len(set(record['candidates'].values()))!=3 or set(record['results'])!=required:
            raise ValueError('candidate inventory differs')
        positive=record['results']['positive']
        if positive['exit']!=0 or positive['errors']!=0 or positive['verified']<7 or positive['diagnostics'] or positive['expected_diagnostic'] is not None:
            raise ValueError('positive proof failed')
        for n,hint in [('wrong_value','partial_slots(entry,x@)'),('wrong_fuel','rt.limits.fuel==entry_fuel-2')]:
            neg=record['results'][n]
            kind='invariant not satisfied at end of loop body'
            if neg['exit']!=1 or neg['errors']!=1 or neg['verified']!=positive['verified']-1 or neg['diagnostics']!=[kind] or neg['expected_diagnostic']!=[kind,hint,1]:
                raise ValueError('unexpected negative proof rejection')
    pin=(HERE/'wasm_float_bits_evidence.json').read_bytes()
    historical,expected=source_expected(pin)
    if v['source_receipt_sha256']!=sha(pin) or v['source_hashes']!=expected or any(sha((HERE/n).read_bytes())!=h for n,h in expected.items()):
        raise ValueError('independent FloatBits source identity differs')
    s=v['source_export']
    if s['exit']!=0 or s['errors']!=0 or s['verified']!=historical['positive']['verified'] or s['verified']<307 or set(v['source_artifacts'])!={'float_bits_spec.vir','libfloat_bits_spec.rlib'}:
        raise ValueError('independent source export failed')

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--igata-bin',type=pathlib.Path,required=True)
    p.add_argument('--verus',type=pathlib.Path,required=True)
    p.add_argument('--output',type=pathlib.Path,required=True)
    p.add_argument('--timeout',type=int,default=180)
    p.add_argument('--min-free-bytes',type=int,default=0)
    p.add_argument('--pause-file',type=pathlib.Path)
    a=p.parse_args()
    for n in ('igata_bin','verus','output','pause_file'):
        if getattr(a,n) is not None: setattr(a,n,getattr(a,n).resolve())
    if a.output.exists(): raise ValueError('output exists')
    with tempfile.TemporaryDirectory(dir=a.output.parent,prefix='igata-typed-float-demo-') as temp:
        temp=pathlib.Path(temp)
        good=temp/'good.wasm'; good.write_bytes(bytes.fromhex((HERE/'typed_float_reinterpret.wasm.hex').read_text()))
        bad=temp/'bad.wasm'; bad.write_bytes(bytes.fromhex((HERE/'typed_float_unsupported.wasm.hex').read_text()))
        def trial(inp,out,prepare):
            return types.SimpleNamespace(**{**vars(a),'input_wasm':inp,'output':out,'prepare_only':prepare,'source_dir':HERE,'source_proof':None})
        unsupported=temp/'unsupported'
        if run(trial(bad,unsupported,True))!=2 or (unsupported/'guest').exists() or (unsupported/'source-model').exists():
            raise RuntimeError('unsupported input not rejected before generation')
        prepared=temp/'prepared'
        if run(trial(good,prepared,True))!=0 or (prepared/'source-model').exists():
            raise RuntimeError('prepare-only path failed or invoked solver')
        if run(trial(good,a.output,False))!=0:
            raise RuntimeError('actual float artifact verification failed')
        u=(unsupported/'unsupported.json').read_bytes(); pre=(prepared/'evidence.json').read_bytes()
        validate_controls(json.loads(u),json.loads(pre),json.loads((a.output/'evidence.json').read_bytes()))
        (a.output/'unsupported-control.json').write_bytes(u)
        (a.output/'preparation-control.json').write_bytes(pre)
        print('actual typed float: exact prepare identity, unsupported-before-compile, four canonical targets and eight proof rejections verified')
if __name__=='__main__': main()
