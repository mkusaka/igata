"""Bounded allowlisted evidence from already verified individual G/R stages."""
import json,math,re
from pathlib import Path
from guard import sha
from gr_gate import NAMES,SCOPES,CASES,SEEDS

EXCEPTION_CLASSES=frozenset(('AssertionError','RuntimeError','FileNotFoundError','ValueError','TimeoutExpired',
    'CalledProcessError','FileExistsError','KeyError','JSONDecodeError','NameError','TypeError',
    'UnicodeDecodeError','OSError','PermissionError','OverflowError','IndexError','AttributeError'))
SOURCE_BASENAMES=('run.py','gr_gate.py','guard.py','stage_report.py')
STAGES=('compiler-build','structural-preflight','ordinary-positive','generation-20270108',
        'generation-20270109','guest-runtime-build','filtered-ordinary-build')
def failure_fields(exc,materials):
    """No message, arguments, traceback text or arbitrary absolute path is emitted."""
    locations={str((materials/n).resolve()):n for n in SOURCE_BASENAMES}
    tb=exc.__traceback__;location=None
    while tb is not None:
        name=locations.get(str(Path(tb.tb_frame.f_code.co_filename).resolve()))
        if name is not None and 0<tb.tb_lineno<=2000:
            location={'basename':name,'line':tb.tb_lineno}
        tb=tb.tb_next
    cls=type(exc).__name__
    return {'error_class':cls if cls in EXCEPTION_CLASSES else 'other','location':location}

def pick(obj,keys):return {k:obj[k] for k in keys.split()}
def safe_value(value):
    if value is None or type(value) in (bool,int):return True
    if type(value) is float:return math.isfinite(value)
    if type(value) is str:
        allowed=set(NAMES)|set(SCOPES)|set(CASES)|{c for values in CASES.values() for c in values}|set(STAGES)|{
            'A','B','A/A','A/B','fresh_inner_ns','fresh_process_ns','warm_inner_ns'}
        return value in allowed or re.fullmatch('[0-9a-f]{64}',value) is not None
    if type(value) is list:return all(safe_value(x) for x in value)
    if type(value) is dict:return all(type(k) is str and re.fullmatch('[A-Za-z0-9_]+',k) and safe_value(x) for k,x in value.items())
    return False

def emit(kind,stage,receipt,value):
    assert stage in STAGES and kind in ('COMPILERS','STRUCTURAL','ORDINARY','GENERATION','BUILD','BUILD_DETAIL','RUNTIME',
                                      'EXTERNAL','STARTUP','RUNTIME_GATE','FILTERED','FILTERED_METRIC')
    payload={'stage':stage,'verified_stage_only':True,'whole_scope_complete':False,
             'candidate_adopted':False,'gate_receipt_sha256':sha(receipt),**value}
    assert safe_value(payload)
    s='IGATA_I32_GR_STAGE_'+kind+' '+json.dumps(payload,sort_keys=True,separators=(',',':'),allow_nan=False)
    assert len(s.encode())<=4096 and '\n' not in s
    print(s,flush=True)

def compilers(ident,receipt,builds):
    values={}
    for arm,b in zip(('A','B'),builds,strict=True):
        assert b['actual_root_compiled'] is True and b['fresh_target'] is True and b['exit']==0 and b['binary_sha256']==ident[arm]
        values[arm]=pick(b,'binary_sha256 binary_bytes target_disk_bytes raw_build_log_sha256')
    emit('COMPILERS','compiler-build',receipt,{'compilers':values})

def structural(pre,receipt):
    rows=[]
    for x in pre['pairs']:
        assert x['workload'] in NAMES and x['scope'] in SCOPES and x['exact_structural_normalization'] is True
        rows.append(pick(x,'workload scope wasm_bytes A_rust_bytes B_rust_bytes B_minus_A_bytes expanded_calls'))
    assert len(rows)==10
    emit('STRUCTURAL','structural-preflight',receipt,{**pick(pre,'pair_count full_scope_count all_equivalent raw_pair_sha256'),'size_rows':rows})

def ordinary(gate,receipt):
    emit('ORDINARY','ordinary-positive',receipt,pick(gate,'actual_positive_common_cases_per_arm exact_fuel_trap_values_per_arm layouts new_width_mutant_executed receipt_sha256'))

def generation(gate,receipt):
    seed=gate['seed'];assert seed in SEEDS
    for x in gate['cells']:
        assert x['workload'] in NAMES and x['scope'] in SCOPES
        emit('GENERATION','generation-'+str(seed),receipt,{'seed':seed,**pick(x,'workload scope A_A_median A_A_range A_B_time_median A_B_time_gate full_initial full_long candidate_medians candidate_all_initial raw_source_delta_bytes')})

def runtime(gate,receipt,out):
    stage='guest-runtime-build'
    for x in gate['build_ratios']:
        assert x['fixture'] in CASES
        emit('BUILD',stage,receipt,pick(x,'fixture ratios median gate'))
    # The parent gate has already verified all 12 exact raw build rows and identity.
    for x in json.loads((out/'builds.json').read_text()):
        assert x['kind'] in CASES and x['arm'] in ('A','B') and x['round'] in (1,2,3)
        emit('BUILD_DETAIL',stage,receipt,{'fixture':x['kind'],'arm':x['arm'],'round':x['round'],
             'binary':pick(x['section'],'binary_sha256 binary_bytes objdump_sha256'),
             'fresh':pick(x['fresh'],'elapsed_ns peak_kib'),'unchanged':pick(x['unchanged'],'elapsed_ns peak_kib')})
    for x in gate['runtime_ratios']:
        assert x['fixture'] in CASES and x['seed'] in SEEDS and x['case'] in CASES[x['fixture']] and x['kind'] in ('A/A','A/B')
        emit('RUNTIME',stage,receipt,pick(x,'fixture seed kind case median range gate'))
    for x in gate['external_runtime']:
        assert x['seed'] in SEEDS and x['case'] in CASES['legacy']
        emit('EXTERNAL',stage,receipt,pick(x,'seed case candidate_over_native_c candidate_over_wasmtime P01_initial P01_long P02_initial P02_long'))
    for x in gate['startup']:
        assert x['seed'] in SEEDS and x['arm'] in ('A','B') and x['scope'] in ('fresh_inner_ns','fresh_process_ns','warm_inner_ns')
        emit('STARTUP',stage,receipt,pick(x,'seed arm scope p50_ns p95_ns p99_ns initial long'))
    emit('RUNTIME_GATE',stage,receipt,pick(gate,'fresh_build_pairs runtime_pairs P04_isolation_measured all_build_gate all_runtime_gate'))

def filtered(gate,receipt,out):
    stage='filtered-ordinary-build'
    emit('FILTERED',stage,receipt,pick(gate,'actual_filtered_workloads tests_per_arm build_plus_test_not_pure_build'))
    # The parent check_filtered gate has already validated this immutable record.
    completed=json.loads((out/'completion.json').read_text())
    for x in completed['rows']:
        assert x['workload'] in NAMES and x['scope']=='entry-filtered'
        a=x['A']['measure'];b=x['B']['measure']
        emit('FILTERED_METRIC',stage,receipt,{'workload':x['workload'],'scope':x['scope'],
             'A':pick(a,'elapsed_ns peak_kib'),'B':pick(b,'elapsed_ns peak_kib'),
             'B_over_A_time':b['elapsed_ns']/a['elapsed_ns'],'B_over_A_rss':b['peak_kib']/a['peak_kib'],
             'build_plus_test_not_pure_build':True})
