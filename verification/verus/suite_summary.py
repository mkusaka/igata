#!/usr/bin/env python3
"""Bounded projection of the existing aggregate JSON; not an acceptance gate."""
import collections
import hashlib
import json
import re

MAX_IDS=512
MAX_FAILURE_CHUNKS=64
MAX_LINE=4096
ID=re.compile(r'[A-Za-z0-9][A-Za-z0-9_.-]{0,127}')
SHA=re.compile(r'[0-9a-f]{64}')
ARTIFACTS=('chain','i32','i64','float-reinterpret','integer-division','compare-convert',
           'typed-scalar','typed-control','typed-float','control','countdown','global',
           'selector','comparison','optimizer-take','optimizer-take-bridge',
           'optimizer-emit-push','optimizer-resolve','optimizer-terminal','optimizer-emit-threshold',
           'memory-helpers','fused-memory','downstream-chain','typed-scalar-sidecar',
           'countdown-failure','countdown-failure-frame','typed-store','i32-extra',
           'bitcounts','typed-bitcount','typed-bitcount-sidecar','typed-store-sidecar',
           'typed-division','typed-division-sidecar')
HISTORICAL=('w03_discriminant','w03_debit','w03_span','w03_number','w03_number_callers','w03_realloc_slots',
            'copy_elision','copy_versions','copy_sequence','store_windows','meter_schedule',
            'countdown_derived_reference','countdown_batch_fragment','countdown_dispatch_frame',
            'contiguous_fill_reference','contiguous_fill_wrap_reference','w03_realloc_contract',
            'abstract_hot_cold_import','abstract_load_import','abstract_ssa_writeback_import',
            'abstract_ssa_schedule_import','abstract_live_dag_closure_import','abstract_worklist_dag_import',
            'abstract_bounded_worklist_completion_import','hosted_pure_math_individual_origins',
            'hosted_generic_first_failure_origin','hosted_br_table_range_origin')
HISTORICAL_SIDECARS=('w03_discriminant','w03_debit','w03_number')
TEMPORAL=('temporal_upstream','temporal_worker','temporal_worker_reply','temporal_wait','temporal_wait_rank')
LIVE_ORDINARY=('chain','i32','i64','float-reinterpret','integer-division','compare-convert','typed-scalar',
               'typed-control','typed-float','control','countdown','global','memory-helpers','fused-memory',
               'downstream-chain','typed-scalar-sidecar','typed-store-memory','typed-store-global',
               'i32-extra','bitcounts','typed-bitcount','typed-division')
REUSED_ORDINARY=('countdown-failure','countdown-failure-frame','typed-bitcount-sidecar',
                  'typed-store-sidecar','typed-division-sidecar')
NA_ORDINARY=('selector','comparison','optimizer-take','optimizer-take-bridge','optimizer-emit-push',
             'optimizer-resolve','optimizer-terminal','optimizer-emit-threshold')
MAX_FAILURES=MAX_IDS+len(ARTIFACTS)+len(HISTORICAL)+len(HISTORICAL_SIDECARS)+len(TEMPORAL)
GROUPS={
    'source':{'pass','expected_rejection','fail'},
    'artifacts':{'pass','fail','blocked'},
    'historical_executable_fragments':{'recorded_origin_pass','fail'},
    'recorded_historical_sidecars':{'recorded_receipt_pass','fail'},
    'temporal':{'pass','fail','blocked'},
    'ordinary_live':{'pass','fail','blocked'},
    'ordinary_reused':{'pass','blocked'},
    'ordinary_not_applicable':{'not_applicable'},
}
# Exact fixed strings from the pinned runner. Unknown or dynamic reason text
# is not printed, reconstructed or hashed as a separate diagnostic.
REASONS={
    'expected exactly one Verus result':'summary_cardinality',
    'historical executable slice has unexpected count or advice/limit diagnostic':'historical_count_or_advisory',
    'resolved extended-load source receipt changed':'source_receipt_identity',
    'resolved extended-load exact source/count/diagnostic mismatch':'source_count_or_diagnostic',
    'resolved extended-load exact imported source/receipt mismatch':'imported_source_identity',
    'resolved extended-load note without exact inherited location':'inherited_note_location',
    'resolved extended-load note outside admitted dependency':'inherited_note_dependency',
    'resolved extended-load unexpected inherited diagnostic':'inherited_note_unexpected',
    'hosted pure math exact source/count/diagnostic mismatch':'pure_math_count_or_diagnostic',
    'hosted pure math terminal footer mismatch':'pure_math_footer',
    'resolved extended-load ordinary terminal footer mismatch':'resolved_footer',
    'independent source proof too small or failed':'source_positive_gate',
    'expected exact negative proof count and source obligations':'source_negative_count',
    'negative lacks a primary source location':'negative_primary_location',
    'negative failed outside its admitted source file':'negative_file',
    'negative did not fail its intended obligation':'negative_obligation',
    'negative did not fail its intended postcondition':'negative_postcondition',
    'named negative failed outside its exact primary source span':'negative_span',
    'missing, duplicate or unexpected negative obligation':'negative_identity',
    'artifact receipt missing expected pinned verifier or proof toolchain':'artifact_toolchain',
    'artifact receipt is invalid JSON or schema':'artifact_receipt_schema',
    'runner failed or produced no exact receipt':'artifact_run_or_receipt',
    'exact strengthened countdown failure/progress receipt failed':'countdown_progress_receipt',
    'exact strengthened countdown raw-frame receipt failed':'countdown_frame_receipt',
    'no successful artifact proof receipt':'blocked_artifact_origin',
    'no successful reusable artifact proof receipt':'blocked_reusable_origin',
    'exact shared typed-control ordinary artifact evidence missing or mismatched':'reused_artifact_identity',
    'upstream library proof not established':'blocked_temporal_upstream',
    'base wait proof not established':'blocked_temporal_wait',
    'fresh rank runner failed or produced no exact receipt':'rank_run_or_receipt',
    'exact independent float source or actual reinterpret controls mismatch':'reinterpret_identity_gate',
    'exact typed float proof/prepare/unsupported control mismatch':'typed_float_gate',
    'exact terminal equal-source match or conditional independent literal rule receipt mismatch':'terminal_gate',
    'exact emit counter/fallback fragment or projected flush contract receipt mismatch':'emit_threshold_gate',
    'exact actual reduction resolver projection/negative receipt mismatch':'resolver_gate',
    'exact reusable typed-scalar sidecar receipt or source-free consumer gate failed':'scalar_sidecar_gate',
    'actual stateful proof, source export, binding or control receipt mismatch':'typed_store_gate',
    'exact additional i32 artifact or reused-source/negative receipt mismatch':'extra_i32_gate',
    'exact six bitcount actual dispatcher/reused-source/negative receipt mismatch':'bitcount_gate',
    'named bitcount proof, exact source/binding/prepare/unsupported control mismatch':'typed_bitcount_gate',
    'exact named bitcount sidecar producer/reproof/consumer identity gate failed':'bitcount_sidecar_gate',
    'exact stateful sidecar producer/consumer/negative gate failed':'store_sidecar_gate',
    'exact named division or source-free signed division receipt/identity gate failed':'division_gate',
    'upstream runner failed or produced no receipt':'temporal_run_or_receipt',
    'worker runner failed or produced no receipt':'temporal_run_or_receipt',
    'reply runner failed or produced no receipt':'temporal_run_or_receipt',
    'wait runner failed or produced no receipt':'temporal_run_or_receipt',
    'upstream source, obligation count, status or toolchain differs':'temporal_identity_or_count',
    'worker proof outcome differs from admitted positive or negatives':'temporal_outcome',
    'reply proof outcome differs from admitted positive or negatives':'temporal_outcome',
    'wait proof outcome differs from admitted obligations':'temporal_outcome',
    'fresh rank outcome differs from exact admitted source obligations':'temporal_outcome',
    'invalid upstream receipt schema':'temporal_schema',
    'invalid worker receipt schema':'temporal_schema',
    'invalid reply receipt schema':'temporal_schema',
    'invalid fresh rank evidence':'temporal_schema',
    'invalid or unmatched exact worker receipt':'temporal_identity_or_schema',
    'invalid or unmatched exact reply receipt':'temporal_identity_or_schema',
    'invalid or unmatched exact wait receipt':'temporal_identity_or_schema',
}
def need(ok):
    if not ok:raise ValueError('summary_projection_invalid')
def integer(n, maximum=10**7):
    return type(n) is int and 0<=n<=maximum
def reason_code(row,group):
    reason=row.get('reason')
    if type(reason) is str and reason in REASONS:
        return REASONS[reason]
    if row.get('status')=='blocked':
        return 'blocked_gate'
    if group in ('historical_executable_fragments','recorded_historical_sidecars'):
        return 'historical_gate_failed'
    if 'exit' in row:
        if row['exit'] is None:return 'process_exit_unavailable'
        if row['exit']!=0:return 'nonzero_process_exit'
        return 'exit_zero_gate_failed'
    return 'unknown_or_unpublished_reason'
def exact_ids(ids):
    need(type(ids) in (list,tuple) and len(ids)<=MAX_IDS and
         all(type(i) is str and ID.fullmatch(i) for i in ids) and len(set(ids))==len(ids))
    return set(ids)
def scalar_counts(row):
    out={}
    for k in ('verified','errors'):
        if k in row:
            need(integer(row[k]))
            out[k]=row[k]
    return out
def group(name,rows,expected,source_polarity=None):
    ids=exact_ids(expected)
    need(type(rows) is dict and set(rows)<=ids)
    need(set(rows)==ids)
    counts=collections.Counter()
    failures=[]
    for key in sorted(ids):
        row=rows[key]
        need(type(row) is dict and type(row.get('status')) is str and row['status'] in GROUPS[name])
        status=row['status'];counts[status]+=1
        if group_is_live(name):
            if status=='blocked':need('exit' not in row)
            else:
                need('exit' in row and (row['exit'] is None or (type(row['exit']) is int and -255<=row['exit']<=255)))
            if status=='pass':need(type(row.get('exit')) is int and row['exit']==0)
        if name=='source' and status in ('pass','expected_rejection'):
            need(type(source_polarity) is dict and source_polarity[key]==(status=='expected_rejection'))
            need(type(row.get('exit')) is int and row['exit']==(0 if status=='pass' else 1)
                 and integer(row.get('verified')) and integer(row.get('errors'))
                 and (row['errors']==0 if status=='pass' else row['errors']>0))
        if name in ('ordinary_reused','ordinary_not_applicable'):
            need('exit' not in row)
        if status in ('fail','blocked'):
            failure={'group':name,'id':key,'status':status,'category':reason_code(row,name),
                     **scalar_counts(row)}
            # Only live groups with an actual recorded exit expose it.
            if group_is_live(name) and 'exit' in row:
                failure['exit']=row['exit']
            failures.append(failure)
    return {'group':name,'registered_ids':len(ids),'status_counts':dict(sorted(counts.items()))},failures
def group_is_live(name):
    return name in ('source','artifacts','temporal','ordinary_live')

def registrations(receipt):
    out={}
    for group_name,key in (('artifact_registration','artifact_registration_error'),
                           ('temporal_registration','temporal_registration_error')):
        if key not in receipt:
            out[group_name]={'error_recorded':False}
        else:
            row=receipt[key];need(type(row) is dict and len(row)<=3)
            counts={}
            for k,v in row.items():
                need(k in ('missing','unregistered','scripts') and type(v) is list and len(v)<=MAX_IDS)
                counts[k+'_count']=len(v)
            out[group_name]={'error_recorded':True,**counts}
    return out

def project(receipt,suite,receipt_sha256,source_ids=()):
    need(type(receipt) is dict and type(receipt.get('registered_suite_passed')) is bool and
         type(receipt_sha256) is str and SHA.fullmatch(receipt_sha256) and suite in ('proof','ordinary'))
    groups=[];failures=[]
    def add(name,rows,ids,polarity=None):
        item,failed=group(name,rows,ids,polarity);groups.append(item);failures.extend(failed)
    if suite=='proof':
        need(type(source_ids) in (tuple,list) and len(source_ids)<=MAX_IDS and
             all(type(row) in (tuple,list) and len(row)==2 and type(row[1]) is bool for row in source_ids))
        labels=[row[0] for row in source_ids]
        exact_ids(labels)
        add('source',receipt['source'],labels,dict(source_ids))
        add('artifacts',receipt['artifacts'],ARTIFACTS)
        add('historical_executable_fragments',receipt['historical_executable_fragments'],HISTORICAL)
        add('recorded_historical_sidecars',receipt['recorded_historical_sidecars'],HISTORICAL_SIDECARS)
        add('temporal',{k:receipt[k] for k in TEMPORAL},TEMPORAL)
        registry=registrations(receipt)
    else:
        rows=receipt['cases']
        need(type(rows) is dict and set(rows)==set(LIVE_ORDINARY)|set(REUSED_ORDINARY)|set(NA_ORDINARY))
        add('ordinary_live',{k:rows[k] for k in LIVE_ORDINARY},LIVE_ORDINARY)
        add('ordinary_reused',{k:rows[k] for k in REUSED_ORDINARY},REUSED_ORDINARY)
        add('ordinary_not_applicable',{k:rows[k] for k in NA_ORDINARY},NA_ORDINARY)
        registry={}
    need(len(failures)<=MAX_FAILURES)
    registration_errors=sum(x['error_recorded'] for x in registry.values())
    consistent=not ((receipt['registered_suite_passed'] and (failures or registration_errors)))
    summarized_reason_present=bool(failures or registration_errors)
    return {'schema':1,'summary_status':'diagnostic_projection_only','suite':suite,
            'projection_consistent_with_success':consistent,
            'failed_gate_reason_present_in_projection':summarized_reason_present if not receipt['registered_suite_passed'] else None,
            'registration_error_groups':registration_errors,
            'registered_suite_passed':receipt['registered_suite_passed'],
            'receipt_file_bytes_sha256':receipt_sha256,'groups':groups,'registration':registry,
            'failure_count':len(failures),'failure_rows_omitted':0,
            'failure_details_complete':True,'child_decoded_log_digests_not_projected':True,
            'failures':failures,
            'scope':'Statuses of original receipt gates; not new proof/count credit.'}

def bounded_line(tag,obj):
    data=json.dumps(obj,sort_keys=True,separators=(',',':'))
    line=tag+' '+data
    need(len(line.encode())+1<=MAX_LINE)
    return line

def pack_failure_chunks(suite,failures):
    """Pack only finite registered rows; keep explicit completeness/count."""
    need(type(failures) is list and len(failures)<=MAX_FAILURES)
    tag='IGATA_VERUS_AGGREGATE_FAILURES'
    lines=[];rows=[];emitted=0
    def line(items):
        return bounded_line(tag,{'suite':suite,'chunk':len(lines)+1,'rows':items})
    for row in failures:
        if len(lines)>=MAX_FAILURE_CHUNKS:break
        try:
            line(rows+[row])
        except ValueError:
            if not rows:break
            lines.append(line(rows));emitted+=len(rows);rows=[]
            if len(lines)>=MAX_FAILURE_CHUNKS:break
            try:line([row])
            except ValueError:break
        rows.append(row)
    if rows and len(lines)<MAX_FAILURE_CHUNKS:
        lines.append(line(rows));emitted+=len(rows)
    return lines,emitted

def summary_lines(result):
    doc=dict(result)
    failures=doc.pop('failures')
    chunks,emitted=pack_failure_chunks(doc['suite'],failures)
    doc['failure_chunks']=len(chunks)
    doc['failure_rows_omitted']=len(failures)-emitted
    doc['failure_details_complete']=emitted==len(failures)
    if not doc['failure_details_complete']:
        doc['summary_status']='diagnostic_projection_incomplete'
    return [bounded_line('IGATA_VERUS_AGGREGATE_SUMMARY',doc),*chunks]

def receipt_digest(receipt,raw):
    need(type(raw) is bytes and len(raw)<=16*1024*1024
         and raw==(json.dumps(receipt,indent=2)+'\n').encode())
    return hashlib.sha256(raw).hexdigest()

def emit(receipt,suite,receipt_sha256,source_ids=()):
    """Best effort only: never replaces the existing receipt or original exit."""
    try:
        result=project(receipt,suite,receipt_sha256,source_ids)
        for line in summary_lines(result):
            print(line,flush=True)
    except Exception:
        try:
            print('IGATA_VERUS_AGGREGATE_SUMMARY '+json.dumps(
                {'summary_status':'unavailable','suite':suite if suite in ('proof','ordinary') else 'unknown'}),
                flush=True)
        except Exception:
            pass


def emit_file(receipt,suite,path,source_ids=()):
    """Read only the receipt just written by the original suite."""
    try:
        with path.open('rb') as handle:
            raw=handle.read(16*1024*1024+1)
        digest=receipt_digest(receipt,raw)
    except Exception:
        digest=None
    emit(receipt,suite,digest,source_ids)
