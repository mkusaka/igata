"""Strict data-only, erasure and original-gate synthetic controls."""
import hashlib,json,sys
from pathlib import Path
import gate,instrument
d=Path(__file__).resolve().parent;p=json.loads((d/'source-pins.json').read_text())
plain=(d/'fixture-plain.rs').read_bytes();generated,sites=instrument.render(plain,p['plain_test_sha256'])
assert instrument.erase(generated)==plain and instrument.sha(generated)==p['instrumented_test_sha256'] and sites==p['sites']
current=(d/'fixture.wat').read_bytes()
assert instrument.sha(current)==p['fixture_wat_sha256']
needle=b'(func $integer (param i32 i32 i32 i32 i32))'
assert current.count(needle)==1 and instrument.sha(current.replace(needle,b'(func $integer (param i32 i32 i32 i32))'))==p['prior_invalid_combined_fixture_wat_sha256']
for x in ('assert_eq!(got_count, want_count, "tiny_host_count");','assert_eq!(got_null, want_null, "tiny_slot_null");','assert_eq!(got_word, want_word, "tiny_relocation_word");'):
    assert plain.count(x.encode())==generated.count(x.encode())==1
root=Path(sys.argv[1]).resolve()
generation_path=root/'docs/verification-evidence/duckdb-tiny-generation-six-actual-success.json'
assert instrument.sha(generation_path.read_bytes())==p['generation_six_success_receipt_sha256']
generation=json.loads(generation_path.read_text())
assert generation['run']==p['generation_six_success_run'] and generation['status']=='actual_generation_only_exact_six_complete'
assert generation['actual']['completion']['valid']==5 and generation['actual']['completion']['intended_validation_rejection']==1 and generation['native_test_executed'] is False
assert generation['actual']['cases'][-1]['classification']=='wasm_validation_type_stack_end' and generation['actual']['cases'][-1]['generated_file_count']==0
original_path=root/'docs/verification-evidence/duckdb-observed-tiny-actual-success.json'
assert hashlib.sha256(original_path.read_bytes()).hexdigest()==p['historical_tiny_success_receipt_sha256']
old=json.loads(original_path.read_text())['actual_observation'];assert old['accepted']
names=sorted(gate.COMMON|set(gate.CASES))
list_raw=(''.join(n+': test\n' for n in names)+'\n10 tests, 0 benchmarks\n').encode()
inventory=gate.inventory(list_raw,0)
binary='f'*64
def sample(case):
    bad=gate.CASES[case];verdict='FAILED' if bad else 'ok'
    stdout=(f'running 1 test\ntest {case} ... {verdict}\ntest result: {verdict}. {int(not bad)} passed; {int(bool(bad))} failed; 0 ignored; 0 measured; 9 filtered out;\n').encode()
    rows=[]
    for site in gate.SITES:
        a,b=(1,1) if site=='table_grow' else ((4,3 if bad=='host_count' else 4) if site=='host_count' else (None,None))
        for event in ('enter','ok'):
            if site==bad and event=='ok':break
            rows.append(dict(case=case,site=site,event=event,line=sites[site]['line'],equal=site!=bad,count_actual=a,count_expected=b))
        if site==bad:break
    stderr=(''.join(gate.PREFIX+json.dumps(x)+'\n' for x in rows)+(f"thread '{case}' panicked at tests/staged.rs:12:5:\nassertion left == right failed: tiny_{bad}\n" if bad else '')).encode()
    return case,101 if bad else 0,stdout,stderr,sites,binary
rows=[gate.selected(*sample(c)) for c in gate.CASES]
assert gate.aggregate(old,inventory,rows,binary)['intended_mutants']==3
rejected=[]
def no(label,fn,*args):
    try:fn(*args)
    except (ValueError,AssertionError,KeyError,UnicodeError):rejected.append(label);return
    raise AssertionError('unexpected admission '+label)
no('wrong plain source pin',instrument.render,plain+b' ',p['plain_test_sha256'])
no('wrong selected inventory',gate.inventory,list_raw.replace(b'staged_wrong_null',b'other'),0)
no('wrong original eight gate',gate.aggregate,{**old,'accepted':False},inventory,rows,binary)
no('missing precise mutant',gate.aggregate,old,inventory,rows[:-1],binary)
case,code,s,e,st,bi=sample('staged_wrong_null')
def replace(label,old,new):no(label,gate.selected,case,code,s,e.replace(old,new,1),st,bi)
no('wrong exit',gate.selected,case,0,s,e,st,bi)
no('wrong selected row',gate.selected,case,code,s.replace(b'staged_wrong_null',b'other'),e,st,bi)
no('filtered mismatch',gate.selected,case,code,s.replace(b'9 filtered',b'8 filtered'),e,st,bi)
replace('wrong site line',b'"line": '+str(sites['slot_null']['line']).encode(),b'"line": 1')
replace('wrong panic marker',b'failed: tiny_slot_null',b'failed: other')
replace('arbitrary raw value',b'"count_actual": null',b'"count_actual": 123')
replace('extra path field',b'"site": "table_grow"',b'"site": "table_grow", "path": "/example/private"')
replace('missing failure marker',b'"site": "slot_null"',b'"site": "other"')
no('extra panic',gate.selected,case,code,s,e+b'other panicked at\n',st,bi)
print(json.dumps({'status':'synthetic_only_no_rust_or_actual_child','original_actual_historical_eight_case_receipt_used_as_identity':True,'source_erasure_exact':True,'only_corrected_import_arity':True,'prior_actual_generation_five_plus_one_identity':True,'synthetic_complete_four_cases':4,'rejected':rejected},sort_keys=True))
