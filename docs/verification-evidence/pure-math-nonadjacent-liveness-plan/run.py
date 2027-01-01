#!/usr/bin/env python3
"""Run exactly one new independent pure math candidate. No Cargo/Igata/ordinary execution."""
import argparse,hashlib,json,os,re,subprocess,sys
from pathlib import Path
from guard import Guard,Stop
from gate import parse,sha,require,name_spans,complete
from synthetic import run as synthetic,guard_controls
from failed_diagnostic import compact_failed_diag,aliases,self_test as diagnostic_self_test
from note_telemetry import observe as observe_notes,validate_reference,self_test as note_self_test
ROOT=Path(__file__).resolve().parent
EXPECTED_BASE='40188ea786f2df859e7875f61e9c45b3e81795a537f9212b0dc7fcb2490a8c23'
EXPECTED_TREE='5f14c25864a75c22eff4e6760962a87ff770c86deca324f427cff83586b2c2c0'
IDS=('nonadjacent-old-local-liveness',)
COUNTS=((188,188,9),)
TOOLCHAIN='1.100.1-x86_64-unknown-linux-gnu'
BUNDLE='https://github.com/verus-lang/verus/releases/download/release/0.2026.12.27.fb52791/verus-0.2026.12.27.fb52791-x86-linux.zip'
BUNDLE_SHA='5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75'
TOOL_FILES={
'verus':'e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8',
'rust_verify':'94945514e48928efc2c1e3589d65debd7be7f51a7d8ef238ffa4988f4d534a21',
'z3':'e583c4186a45e72411fa2cb2048401eed03f0f8e5f24694676a8f6271a50b765',
'vstd.vir':'b9d17932cd505ad723e48c6afc95bd29845fa182aac294cd8c1bbadc092d73a0',
'libvstd.rlib':'3f868322834bdfcb9989b329582d594a5fe608da26848717d1103e4ff571c461',
'version.json':'e6714fd6284a22ba57280591473f072058c2a5ea2292566078622ed74caac5ea'}
FLAGS=['--crate-type','lib','--num-threads','1','--no-cheating','--multiple-errors','10']
MAX_EVIDENCE=8*1024**2
CORE_PATHS=frozenset(('README.md','cases.json','failed_diagnostic.py','gate.py','guard.py','nonadjacent-old-local-liveness/wasm_nonadjacent_liveness.rs.in','nonadjacent-old-local-liveness/wasm_nonadjacent_liveness_negative.rs.in','note-reference.json','note_telemetry.py','run.py','source-review.json','synthetic-plan.json','synthetic.py',))
def digest_file(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def bound_file(base,relative,expected,size=None):
    require(not relative.startswith('/') and '..' not in Path(relative).parts,'unsafe_material_path')
    p=base/relative
    require(p.is_file() and not p.is_symlink() and p.resolve()==p.absolute() and p.stat().st_size<2*1024**2,'material_type_or_size')
    b=p.read_bytes()
    require(sha(b)==expected and (size is None or len(b)==size),'material_digest_or_size')
    return b
def git(base,*argv):return subprocess.check_output(['git','-C',str(base),*argv],stderr=subprocess.PIPE,timeout=10).decode().strip()
def unique_pairs(pairs):
    d=dict(pairs)
    require(len(d)==len(pairs),'duplicate_json_key')
    return d
def load_json_file(p):
    require(p.is_file() and not p.is_symlink() and p.resolve()==p.absolute() and p.stat().st_size<2*1024**2,'material_type_or_size')
    return json.loads(p.read_text(),object_pairs_hook=unique_pairs)
def preflight(base):
    require(__debug__,'synthetic_assertions_disabled')
    require(git(base,'rev-parse','HEAD')==EXPECTED_BASE and git(base,'rev-parse','HEAD^{tree}')==EXPECTED_TREE,'baseline_identity')
    require(not git(base,'status','--porcelain=v1','--untracked-files=all'),'baseline_dirty')
    core=load_json_file(ROOT/'material-core.json')
    manifest=load_json_file(ROOT/'materials-sha256.json')
    require(type(core) is dict and type(manifest) is dict and set(core)==CORE_PATHS,'core_inventory')
    require(set(manifest)==CORE_PATHS|{'material-core.json','workflow.yml'},'manifest_inventory')
    require(all(type(h) is str and re.fullmatch(r'[0-9a-f]{64}',h) for h in manifest.values()),'manifest_digest_shape')
    require(all(manifest[k]==core[k] for k in CORE_PATHS),'manifest_core_mismatch')
    dirs={str(p.parent) for k in manifest for p in (Path(k),*Path(k).parents) if str(p.parent)!='.'}
    actual={str(p.relative_to(ROOT)):p for p in ROOT.rglob('*')}
    require(set(actual)==set(manifest)|{'materials-sha256.json'}|dirs,'material_inventory')
    require(all(actual[k].is_dir() and not actual[k].is_symlink() and actual[k].resolve()==actual[k].absolute() for k in dirs),'material_directory_identity')
    for rel,h in manifest.items():bound_file(ROOT,rel,h)
    cases=load_json_file(ROOT/'cases.json')
    require(tuple(c['id'] for c in cases)==IDS,'candidate_inventory')
    reference=load_json_file(ROOT/'note-reference.json')
    reference_rows=validate_reference(reference)
    require(reference['source_sha256']=='2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076' and reference['verifier_sha256']==TOOL_FILES['verus'],'note_reference_provenance')
    require(reference['receipt_sha256']=='3cd3adeb33f919c99dd0749e5394f8b52f519e2d74f5fe2d2863787ab7ea4e72' and reference['historical_raw_sha256']=='11ce37ab43c22575e99847c8d8f0cfaa7a81ef83d9adea21edf5dcdbb96e84d6','note_reference_provenance')
    sources={};all_sources={}
    for c,(exact,minimum,count) in zip(cases,COUNTS):
        require((c['positive_exact'],c['positive_minimum'],len(c['negative_expected']))==(exact,minimum,count),'candidate_scope_count')
        require(c['known_note_templates']==[],'note_gate_unchanged')
        data={}
        for mode in ('positive','negative'):
            name=c[mode+'_name']
            require(re.fullmatch(r'[A-Za-z0-9_]+\.rs',name) is not None,'source_name')
            data[name]=bound_file(ROOT,c['id']+'/'+name+'.in',c[mode+'_sha256'],c[mode+'_bytes'])
        for row in c['dependencies']+c['source_anchors']:
            b=bound_file(base,row['path'],row['sha256'],row['bytes'])
            if row in c['dependencies']:
                require(row['path'].startswith('verification/') and row['path'].endswith('.rs'),'dependency_scope')
                name=Path(row['path']).name
                require(name not in data,'duplicate_dependency')
                data[name]=b
        require(set(d for b in data.values() for d in re.findall(r'#\[path="([^"]+)"\]',b.decode()))==set(data)-{c['negative_name']},'dependency_closure')
        sources[c['id']]=data[c['negative_name']].decode()
        require(name_spans(sources[c['id']])==c['negative_expected'],'negative_identity')
        all_sources[c['id']]=data
    synthetic_result=synthetic(cases,sources)
    require(synthetic_result=={'accepted_synthetic_cases':3,'rejected_adverse_controls':27,'solver_invocations':0,'ordinary_invocations':0},'synthetic_gate')
    controls=guard_controls();require(controls=={'guard_accepts':1,'guard_refusals':12},'guard_synthetic_gate')
    v=version_controls();require(v=={'version_exact_accepts':1,'version_exact_refusals':8},'version_synthetic_gate')
    d=diagnostic_self_test();require(d=={'diagnostic_controls':14,'accepted_proof_results':0},'diagnostic_synthetic_gate')
    nt=note_self_test();require(nt=={'note_telemetry_controls':18,'accepted_proof_results':0},'note_telemetry_synthetic_gate')
    observed={**synthetic_result,**controls,**v,**d,**nt}
    plan=load_json_file(ROOT/'synthetic-plan.json')
    require(plan=={'status':'source_only_expected_controls_not_executed','expected':observed,'strict_gate':'unchanged','actual_execution':False},'synthetic_plan_mismatch')
    return cases,sources,all_sources,reference_rows,observed
def compact(tag,obj):
    s=json.dumps(obj,sort_keys=True,separators=(',',':'))
    require(len(s.encode())<=4096,'compact_bound')
    print('IGATA_PURE_MATH_'+tag+' '+s,flush=True)
def write_receipt(out,name,obj):
    b=(json.dumps(obj,sort_keys=True,indent=2)+'\n').encode()
    require(sum(p.stat().st_size for p in out.iterdir() if p.is_file())+len(b)<=MAX_EVIDENCE,'artifact_size')
    with (out/name).open('xb') as f:f.write(b)
VERSION_BANNER="Verus\n  Version: 0.2026.12.27.fb52791\n  Profile: release\n  Platform: linux_x86_64\n  Toolchain: 1.100.1-x86_64-unknown-linux-gnu (overridden by environment variable RUSTUP_TOOLCHAIN)\n\n".encode('ascii')
VERSION_BANNER_SHA='924a8098221ad21a36b156cef59f54bb2581dec4996a3c9564cc7daead89a4e0'
def validate_version(raw):
    require(type(raw) is bytes and raw==VERSION_BANNER and sha(raw)==VERSION_BANNER_SHA,'exact_version_banner')
def version_controls():
    validate_version(VERSION_BANNER)
    bads=[VERSION_BANNER.replace(b'  Version:',b'Version:'),VERSION_BANNER.replace(b'fb52791',b'0000000'),VERSION_BANNER.replace(b'Profile: release',b'Profile: debug'),VERSION_BANNER.replace(b'linux_x86_64',b'linux_aarch64'),VERSION_BANNER.replace(TOOLCHAIN.encode(),b'1.101.0-x86_64-unknown-linux-gnu'),VERSION_BANNER+b'unknown\n',VERSION_BANNER.rstrip(),VERSION_BANNER.replace(b'Verus\n',b'Wrong\n')]
    for raw in bads:
        try:validate_version(raw)
        except ValueError as exc:require(exc.args==('exact_version_banner',),'unexpected_version_reason')
        else:raise AssertionError('wrong version accepted')
    return {'version_exact_accepts':1,'version_exact_refusals':len(bads)}
def setup(g,scratch,env):
    stages=[]
    def step(name,argv,timeout):
        code,b=g.child(name,argv,scratch,env,timeout);stages.append({'stage':name,'exit':code,'raw_sha256':sha(b),'raw_bytes':len(b)})
        compact('SETUP_STEP',stages[-1]);require(code==0,'setup_stage_exit')
        return b
    step('rustup',['rustup','toolchain','install',TOOLCHAIN,'--profile','minimal'],360)
    bundle=scratch/'verus.zip'
    step('download',['curl','--fail','--show-error','--silent','--location','--proto','=https','--tlsv1.2',BUNDLE,'--output',str(bundle)],180)
    require(digest_file(bundle)==BUNDLE_SHA,'verus_bundle_sha')
    dest=scratch/'bundle';dest.mkdir()
    step('extract',['unzip','-q',str(bundle),'-d',str(dest)],120)
    verus=dest/'verus-x86-linux'
    def check_tools():
        require(all((verus/f).is_file() and not (verus/f).is_symlink() and digest_file(verus/f)==h for f,h in TOOL_FILES.items()),'verus_tool_digest')
    check_tools()
    version=step('version',[str(verus/'verus'),'--version'],30)
    validate_version(version)
    check_tools()
    return verus,check_tools,stages
def proof(g,verus,check_tools,c,sources,data,reference_rows,scratch,out,env):
    case=scratch/c['id'];case.mkdir()
    for name,b in data.items():
        with (case/name).open('xb') as f:f.write(b)
    def identity():
        require({p.name for p in case.iterdir()}==set(data),'proof_inventory_changed')
        require(all((case/k).read_bytes()==b for k,b in data.items()),'proof_bytes_changed')
        check_tools();g.check()
    record={'id':c['id'],'candidate_adopted':False,'source_sha256':{name:sha(b) for name,b in data.items()},'scope':c['scope'],'flags':FLAGS,'stages':{}}
    verified=None
    for mode in ('positive','negative'):
        name=c[mode+'_name'];identity()
        exit_code,raw=g.child(c['id']+'-'+mode,[str(verus/'verus'),*FLAGS,name],case,env,90)
        identity()
        stage={'exit':exit_code,'raw_sha256':sha(raw),'raw_bytes':len(raw),'accepted':False}
        try:
            result=parse(c,mode,exit_code,raw,sources,verified)
        except (UnicodeError,ValueError) as e:
            # Only fixed parser reason identifiers, never arbitrary raw/exception text.
            reason=e.args[0] if type(e) is ValueError and len(e.args)==1 and re.fullmatch(r'[a-z0-9_]{1,80}',str(e.args[0])) else 'unknown_or_unpublishable'
            stage['reason']=reason
            try:
                dependency_names={Path(x['path']).name for x in c['dependencies']}
                stage['diagnostic']=compact_failed_diag(raw,aliases(c['id'],data,case,dependency_names))
            except (ValueError,UnicodeError,TypeError,KeyError):
                stage['diagnostic']={'status':'failed_strict_gate_diagnostic_only','parse_state':'diagnostic_unavailable','raw_sha256':sha(raw),'raw_bytes':len(raw)}
            try:
                stage['note_telemetry']=observe_notes(raw,mode,aliases(c['id'],data,case,dependency_names),reference_rows)
            except (ValueError,UnicodeError,TypeError,KeyError,NameError,OverflowError):
                stage['note_telemetry']={'status':'not_verified_diagnostic_only','accepted_proof_results':0,'parse_state':'unavailable','raw_sha256':sha(raw),'raw_bytes':len(raw)}
        else:
            stage.update(result);stage['accepted']=True;verified=result['verified']
            # Compact structured evidence only; no raw proof output is uploaded.
        record['stages'][mode]=stage
        compact('STAGE',{'id':c['id'],'mode':mode,**{k:v for k,v in stage.items() if k not in ('diagnostic','note_telemetry')}})
        if 'diagnostic' in stage:compact('DIAGNOSTIC',{'id':c['id'],'mode':mode,**stage['diagnostic']})
        if 'note_telemetry' in stage:compact('NOTE_TELEMETRY',{'id':c['id'],'mode':mode,**stage['note_telemetry']})
        if not stage['accepted']:break
    record['accepted']=set(record['stages'])=={'positive','negative'} and all(s['accepted'] for s in record['stages'].values())
    write_receipt(out,c['id']+'.json',record)
    return record
def main():
    ap=argparse.ArgumentParser();ap.add_argument('--base',type=Path,required=True);ap.add_argument('--scratch',type=Path);ap.add_argument('--out',type=Path);ap.add_argument('--self-test',action='store_true');ns=ap.parse_args()
    cases,sources,all_sources,reference_rows,syn=preflight(ns.base.resolve())
    compact('PREFLIGHT',{'baseline':EXPECTED_BASE,'tree':EXPECTED_TREE,'candidate_ids':list(IDS),'synthetic':syn,'material_manifest_sha256':digest_file(ROOT/'materials-sha256.json')})
    if ns.self_test:return 0
    require(os.environ.get('GITHUB_ACTIONS')=='true' and os.environ.get('RUNNER_OS')=='Linux' and ns.scratch and ns.out,'hosted_only')
    temp=Path(os.environ['RUNNER_TEMP']).resolve(strict=True)
    scratch=ns.scratch.resolve();out=ns.out.resolve()
    require(scratch.parent==temp and out.parent==temp and scratch!=out and not scratch.exists() and not out.exists(),'fresh_scoped_scratch')
    scratch.mkdir();out.mkdir()
    guard=None;records={};setup_stages=[]
    try:
        guard=Guard(scratch);env={**os.environ,'RUSTUP_HOME':str(scratch/'rustup'),'RUSTUP_TOOLCHAIN':TOOLCHAIN,'CARGO_NET_OFFLINE':'true','PYTHONDONTWRITEBYTECODE':'1','NO_COLOR':'1','TERM':'dumb'}
        # rustup install requires network; Verus/Cargo build is not invoked.
        verus,check_tools,setup_stages=setup(guard,scratch,env)
        for c in cases:
            rec=proof(guard,verus,check_tools,c,sources[c['id']],all_sources[c['id']],reference_rows,scratch,out,env)
            records[c['id']]=rec['accepted']
        check_tools();require(git(ns.base.resolve(),'rev-parse','HEAD')==EXPECTED_BASE and git(ns.base.resolve(),'rev-parse','HEAD^{tree}')==EXPECTED_TREE and not git(ns.base.resolve(),'status','--porcelain=v1','--untracked-files=all'),'baseline_after')
        guard_snapshot=guard.snapshot()
        accepted=complete(cases,records)
        result={'complete':accepted,'status':'pure_math_batch_verified' if accepted else 'pure_math_batch_incomplete','accepted_cases':records,'candidate_adopted':False,'setup':setup_stages,'tools':TOOL_FILES,'baseline':EXPECTED_BASE,'tree':EXPECTED_TREE,'guard':guard_snapshot}
        write_receipt(out,'completion.json',result)
        compact('COMPLETE',result)
        return 0 if accepted else 1
    except (Stop,ValueError,OSError,RuntimeError,subprocess.SubprocessError) as exc:
        # No traceback or dynamic values. Retain earlier independently sealed case receipts.
        reason=exc.args[0] if len(exc.args)==1 and exc.args[0] in ('resource_or_deadline','child_time_or_log','child_log_limit','child_cleanup','setup_stage_exit','verus_bundle_sha','verus_tool_digest','exact_version_banner','proof_inventory_changed','proof_bytes_changed','baseline_after','artifact_size','compact_bound') else 'unknown_or_unclassified'
        result={'complete':False,'status':'pure_math_batch_guard_or_setup_failure','failure_class':reason,'accepted_cases':records,'candidate_adopted':False,'baseline':EXPECTED_BASE,'tree':EXPECTED_TREE,'last_process':guard.last if guard is not None else None}
        write_receipt(out,'failure.json',result);compact('FAILURE',result)
        return 1
if __name__=='__main__':
    try:raise SystemExit(main())
    except (AssertionError,ValueError,OSError,RuntimeError,subprocess.SubprocessError):
        compact('FAILURE',{'complete':False,'status':'pure_math_preflight_failure'})
        raise SystemExit(1)
