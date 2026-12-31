"""Candidate pure observation record parser. Does not launch or modify a child.

The caller must independently capture actual identity/launch/return/oracle facts.
Unknown/failure cannot become a passing receipt. No raw path or log line is emitted.
"""
from __future__ import annotations
import hashlib,json,re
COMMON=(
 'duckdb_init_host::tests::bounded_program_name_never_partially_writes_on_failure',
 'duckdb_init_host::tests::malformed_or_unrecognized_calls_fail_without_registration',
 'duckdb_init_host::tests::registers_only_known_bounded_metadata',
 'duckdb_table_fixture::tests::checks_binding_order_before_global_rewrites',
 'duckdb_table_fixture::tests::checks_counts_for_direct_host_calls_only',
 'duckdb_table_fixture::tests::rejects_slot_mutations_before_installing_any_slots',
)
CASES={'tiny':frozenset((*COMMON,'adapter_rejects_wrong_supported_signatures_and_malformed_calls','generated_guest_calls_only_known_constructor_hooks')),
       'official':frozenset((*COMMON,'constructors_match_the_official_worker'))}
CASE_LINE=re.compile(r'^test (\S+) \.\.\. (ok|FAILED|ignored)$')
SUMMARY=re.compile(r'^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;')
MARKERS={'assertion':'assertion failed','assert_eq':'assertion `left == right` failed','unwrap':'called `Result::unwrap()`','memory_mismatch':'linear memory mismatch at byte','panic':'panicked at'}
HEX=re.compile(r'^[0-9a-f]{64}$')
GUARDS={'none','resource','timeout','oom','observation','unknown'}
IDENTITIES={'verified','missing','changed','wrong_format','unknown'}
LAUNCH_ERRORS={'missing_file','permission','exec_format','other_spawn_error','unknown'}


def digest(data:bytes)->str:return hashlib.sha256(data).hexdigest()


def parse(raw:bytes|None, profile:str)->dict:
    allowed=CASES[profile]
    if raw is None:return {'status':'not_observed','raw_sha256':None,'exact_case_summary':False}
    result={'status':'observed','raw_sha256':digest(raw),'raw_bytes':len(raw),'exact_case_summary':False}
    # No unbounded raw log processing in this compact parser.
    if len(raw)>1024*1024:result['status']='raw_over_limit';return result
    try:text=raw.decode('utf-8',errors='strict')
    except UnicodeDecodeError:result['status']='raw_decode_failed';return result
    rows=[];starts=[];sums=[];unknown=0
    for line in text.splitlines():
        if m:=CASE_LINE.fullmatch(line):
            if m[1] in allowed:rows.append((m[1],m[2]))
            else:unknown+=1
        if m:=re.fullmatch(r'running (\d+) tests?',line):starts.append(int(m[1]))
        if m:=SUMMARY.match(line):sums.append([m[1],*(int(x) for x in m.groups()[1:])])
    passed=sorted(n for n,s in rows if s=='ok');failed=sorted(n for n,s in rows if s=='FAILED');ignored=sorted(n for n,s in rows if s=='ignored')
    duplicate=len(rows)!=len(set(n for n,_ in rows))
    exact=(starts==[len(allowed)] and sums==[['ok',len(allowed),0,0,0,0]]
           and set(passed)==allowed and not failed and not ignored and not unknown and not duplicate)
    # Only allowlisted case names and marker counts; never arbitrary raw text,
    # error messages, paths, symbols, arguments, values or unknown test names.
    result.update(start_count=len(starts),summary_count=len(sums),summary=sums[0] if len(sums)==1 else None,
                  passed=passed,failed=failed,ignored=ignored,unknown_case_count=unknown,duplicate_case=duplicate,
                  markers={k:text.count(v) for k,v in MARKERS.items()},exact_case_summary=exact)
    return result


def observe(profile:str,facts:dict,raw:bytes|None)->dict:
    if profile not in CASES:raise ValueError('unknown fixed fixture profile')
    # Explicit allowlisted facts; caller must persist the original raw/identity receipts elsewhere.
    names={'build_verified','binary_identity','binary_sha256','binary_bytes','format_verified','launch_attempted',
           'launch_error','child_exit','child_signal','guard','wrapper_exit','oracle_verified'}
    if set(facts)!=names:raise ValueError('missing or extra observation facts')
    for k in ['build_verified','format_verified','launch_attempted','oracle_verified']:
        if facts[k] is not None and type(facts[k]) is not bool:raise ValueError('invalid boolean observation')
    if facts['binary_identity'] not in IDENTITIES or facts['guard'] not in GUARDS:raise ValueError('unknown identity or guard class')
    if facts['launch_error'] is not None and facts['launch_error'] not in LAUNCH_ERRORS:raise ValueError('unknown launch category')
    if facts['binary_sha256'] is not None and (type(facts['binary_sha256']) is not str or not HEX.fullmatch(facts['binary_sha256'])):raise ValueError('invalid digest')
    for k in ['binary_bytes','child_exit','child_signal','wrapper_exit']:
        v=facts[k]
        if v is not None and (type(v) is not int or v<0 or (k in ('binary_bytes','child_signal') and v==0)):raise ValueError('invalid numeric observation')
    if facts['child_exit'] is not None and facts['child_signal'] is not None:raise ValueError('contradictory child result')
    if facts['launch_error'] is not None and (facts['launch_attempted'] is not True or facts['child_exit'] is not None or facts['child_signal'] is not None):raise ValueError('contradictory spawn observation')
    if any(facts[k] is not None for k in ('child_exit','child_signal')) and facts['launch_attempted'] is not True:raise ValueError('result without launch')
    oracle=parse(raw,profile)
    if facts['guard']!='none':classification='outer_resource_or_observation_rejection'
    elif facts['build_verified'] is not True:classification='build_receipt_unverified'
    elif (facts['binary_identity']!='verified' or facts['binary_sha256'] is None or facts['binary_bytes'] is None or facts['format_verified'] is not True):classification='prelaunch_binary_identity_unverified'
    elif facts['launch_attempted'] is not True:classification='launch_not_observed'
    elif facts['launch_error'] is not None:classification='spawn_error'
    elif facts['child_signal'] is not None:classification='child_signal'
    elif facts['child_exit'] is None:classification='child_return_unobserved'
    elif facts['child_exit']!=0:classification='child_nonzero_exit'
    elif not oracle['exact_case_summary'] or facts['oracle_verified'] is not True:classification='child_zero_oracle_unaccepted'
    elif facts['wrapper_exit']!=0:classification='wrapper_result_unaccepted'
    else:classification='exact_observation_pass'
    result={'scope':'observation only; no claim of execution or verified fixture beyond independently supplied actual facts',
            'profile':profile,'classification':classification,'accepted':classification=='exact_observation_pass','facts':facts,'oracle':oracle}
    compact=json.dumps(result,separators=(',',':'),sort_keys=True).encode()
    if len(compact)>4096:raise ValueError('compact observation exceeds 4KiB')
    return result
