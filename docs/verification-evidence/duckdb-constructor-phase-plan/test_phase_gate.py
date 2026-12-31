"""Synthetic data-only controls on top of the unchanged original observer."""
import argparse,importlib.util,json
from pathlib import Path
import phase_gate as p
a=argparse.ArgumentParser();a.add_argument('--original-observer',type=Path,required=True);args=a.parse_args()
spec=importlib.util.spec_from_file_location('original_observer',args.original_observer);o=importlib.util.module_from_spec(spec);spec.loader.exec_module(o)
def raw(items):return ('\n'.join(json.dumps(x,sort_keys=True) for x in items)+'\n').encode()
def phase(n):return {'case':p.CASE,'event':'phase_ok','phase':n}
def fail():
    return {'case':p.CASE,'event':'assertion_failure','phase':'fixtures','site':'host_total_count','line':68,'ordinal':0,'observation':{'kind':'count','actual':42,'expected':43}}
facts={'build_verified':True,'binary_identity':'verified','binary_sha256':'f'*64,'binary_bytes':1024,'format_verified':True,'launch_attempted':True,'launch_error':None,'child_exit':0,'child_signal':None,'guard':'none','wrapper_exit':0,'oracle_verified':True}
passes=('running 7 tests\n'+''.join('test '+n+' ... ok\n' for n in sorted(o.CASES['official']))+'test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;\n').encode()
fail_raw=('running 7 tests\n'+''.join('test '+n+' ... ok\n' for n in o.COMMON)+'test '+p.CASE+' ... FAILED\ntest result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out;\n').encode()
ok=o.observe('official',facts,passes)
bad=o.observe('official',{**facts,'child_exit':101,'wrapper_exit':1,'oracle_verified':False},fail_raw)
full=raw([phase(n) for n in p.PHASES])
assert ok['accepted'] and not bad['accepted']
assert p.combine(ok,full)['accepted']
assert not p.combine(bad,full)['accepted']
assert not p.combine(ok,raw([phase('fixtures')]))['accepted']
assert p.combine(bad,raw([fail()]))['failure_site_observed']
assert not p.combine(ok,raw([fail()]))['accepted']
rejected=[]
def reject(label,items):
    try:p.parse(raw(items))
    except (ValueError,UnicodeError):rejected.append(label);return
    raise AssertionError('unexpected accepted '+label)
reject('out of order phase',[phase('linked')])
reject('duplicate phase',[phase('fixtures'),phase('fixtures')])
reject('wrong site line',[{**fail(),'line':69}])
reject('wrong stage site',[{**fail(),'site':'relocation_call','line':106}])
reject('raw path field',[{**fail(),'path':'/example/private'}])
reject('unbounded numeric',[{**fail(),'observation':{'kind':'count','actual':2**40,'expected':43}}])
reject('arbitrary text',[{**fail(),'observation':{'kind':'count','actual':'unexpected text','expected':43}}])
reject('unknown observation shape',[{**fail(),'observation':{'kind':'other','actual':42,'expected':43}}])
reject('event after failure',[fail(),phase('fixtures')])
reject('unknown case',[{**fail(),'case':'unknown'}])
print(json.dumps({'status':'synthetic_diagnostic_only_no_actual_rust_or_giant_execution','original_gate_mandatory':True,'positive_combinations':5,'rejected':rejected},sort_keys=True))
