#!/usr/bin/env python3
"""Inert observer prototype for a future approved D-stage replay. No proof mutation."""
import argparse, hashlib,json,re
from pathlib import Path
OPS=('add','mul','and','rotl')
CASES=('positive','wrong_value','wrong_fuel','wrong_helper_width')
FILES=('verify_i32.py','verify_chain.py','i32_add_helper.py')
FUNCTIONS=('main','run','verify','extract','called','function_parts','wrong_value','wrong_width','replace_once','make_overlay','annotate_leaf')
ERRORS=(
    ('missing_summary',r'missing verification summary; not a proof result'),
    ('positive_proof_failure',r'positive verification failed \(exit [0-9]+\)'),
    ('negative_marker_or_count_rejection',r'negative did not fail its proof obligation \(exit [0-9]+\)'),
    ('negative_verified_count_rejection',r'negative failure count is not exactly one obligation'),
    ('unsupported_value_mutation',r'unsupported emitted value assignment for negative control'),
    ('unsupported_emitted_signature',r'expected exactly one emitted signature: .*'),
    ('unsupported_part_count',r'expected one emitted part'),
    ('missing_actual_runtime',r'actual i32 helper caller lacks generated native implementation'),
    ('unsupported_helper_shape',r'unknown actual i32 helper call shape|missing or duplicate actual i32 helper|actual i32 helper body outside supported experimental cut'),
    ('unexpected_helper_non_add',r'unexpected i32 add helper in non-add fixture'),
    ('erasure_gate_rejection',r'i32 helper ghost erasure changes executable body|overlay did not preserve body|erasing the proof prefix did not preserve the body'),
    ('ordinary_identity_rejection',r'proof modified ordinary generated source'))
def sha(b):return hashlib.sha256(b).hexdigest()
def content(path):
    assert path.is_file() and not path.is_symlink() and path.stat().st_size<=25*1024**2
    return path.read_bytes()
def counts(text):
    return [[int(a),int(b)] for a,b in re.findall(r'verification results:: (\d+) verified, (\d+) errors',text)]
ANCHORS={
    'leaf0':'fn leaf0','dispatch_f0':'fn f0','helper':'wasm_i32_add',
    'binary_slots':'binary_slots(','raw_slot_i32':'raw_slot_i32(',
    'helper_contract':'ensures result==i32_add',
    'wasm_i32_binary':'wasm_i32_binary(','transition':'i32_binary_transition(',
    'model_store':'model_store(','fuel':'final(rt).fuel','high_slots':'final(hi)',
}
def diagnostic_summary(text):
    classes={k:0 for k in ('postcondition','assertion','precondition','type_mismatch','missing_symbol','other')}
    anchors=set();current=False
    for line in text.splitlines():
        if re.match(r'^error(?:\[[A-Z][0-9]+\])?:',line):
            current=True
            if line.startswith('error: aborting due to'):current=False;continue
            if 'postcondition not satisfied' in line:classes['postcondition']+=1
            elif 'assertion failed' in line:classes['assertion']+=1
            elif 'precondition not satisfied' in line:classes['precondition']+=1
            elif 'mismatched types' in line or 'type mismatch' in line:classes['type_mismatch']+=1
            elif 'cannot find' in line or 'unresolved import' in line:classes['missing_symbol']+=1
            else:classes['other']+=1
        elif line.startswith(('verification results::','Traceback (most recent call last):','warning:')):current=False
        if current:
            anchors.update(k for k,v in ANCHORS.items() if v in line)
    return {'diagnostic_class_counts':classes,'allowlisted_diagnostic_anchors':sorted(anchors)}
def diagnose(raw,proof_root,exit_code):
    assert type(exit_code) is int and exit_code!=0 and proof_root.is_dir() and not proof_root.is_symlink()
    text=raw.decode('utf-8',errors='replace')
    frames=[]
    for line in text.splitlines():
        # Output only allowlisted basenames/functions and integer line numbers; never paths or raw text.
        m=re.match(r'^\s*File "([^"]+)", line ([0-9]+), in ([A-Za-z_][A-Za-z0-9_]*)$',line)
        if m and Path(m[1]).name in FILES and m[3] in FUNCTIONS:frames.append([Path(m[1]).name,int(m[2]),m[3]])
    classification='unknown'
    for line in reversed(text.splitlines()):
        m=re.fullmatch(r'(?:ValueError|RuntimeError): (.*)',line)
        if m:
            for label,pattern in ERRORS:
                if re.fullmatch(pattern,m[1]):classification=label;break
            break
        if line.startswith('subprocess.TimeoutExpired: '):classification='child_timeout';break
        if line.startswith('subprocess.CalledProcessError: '):classification='child_exit';break
    records=[];last_case_summary=None
    for op in OPS:
        folder=proof_root/op/'proof'
        if not folder.exists():continue
        assert folder.is_dir() and not folder.is_symlink() and not folder.parent.is_symlink()
        for candidate in CASES:
            if op!='add' and candidate=='wrong_helper_width':continue
            source=folder/f'{op}_{candidate}.rs';log=source.with_suffix('.log')
            if not source.exists() and not log.exists():continue
            assert source.exists()
            row={'op':op,'case':candidate,'source_sha256':sha(content(source))}
            if log.exists():
                dat=content(log);lines=dat.decode('utf-8',errors='replace');row.update(log_sha256=sha(dat),solver_report_counts=counts(lines),postcondition_diagnostics=sum(l.startswith('error: postcondition not satisfied') for l in lines.splitlines()),helper_contract_marker='ensures result==i32_add' in lines,other_error_count=sum(l.startswith('error:') and not l.startswith(('error: postcondition not satisfied','error: aborting due to')) for l in lines.splitlines()))
            else:row.update(log_sha256=None,solver_report_counts=[])
            records.append(row)
            last_case_summary={'op':op,'case':candidate,'observed_case_log':log.exists(),**diagnostic_summary(lines if log.exists() else text)}
    # Bounded, narrow receipt: raw guard/child logs & proof sources still preserved in future artifact.
    result={'stage':'d-proof-i32','exit':exit_code,'raw_log_sha256':sha(raw),'classification':classification,'frames':frames[-5:],'raw_solver_report_counts':counts(text),'raw_diagnostic_summary':diagnostic_summary(text),'last_observed_case_diagnostic_summary':last_case_summary,'case_receipts':records,'candidate_adopted':False,'proof_stage_completed':False}
    encoded=json.dumps(result,sort_keys=True,separators=(',',':'))
    if len(('IGATA_I32_D_FAILURE '+encoded).encode())>4096:
        # Bound strictly without discarding source/log identities: compact case array.
        result['case_receipts']=[[x['op'],x['case'],x['source_sha256'],x.get('log_sha256'),x.get('solver_report_counts'),x.get('postcondition_diagnostics'),x.get('other_error_count'),x.get('helper_contract_marker')] for x in records]
        encoded=json.dumps(result,sort_keys=True,separators=(',',':'))
    assert len(('IGATA_I32_D_FAILURE '+encoded).encode())<=4096
    return encoded
def main():
    p=argparse.ArgumentParser();p.add_argument('--raw-log',type=Path,required=True);p.add_argument('--proof-root',type=Path,required=True);p.add_argument('--exit-code',type=int,required=True)
    a=p.parse_args();print('IGATA_I32_D_FAILURE '+diagnose(content(a.raw_log),a.proof_root,a.exit_code),flush=True)
if __name__=='__main__':main()
