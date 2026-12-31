#!/usr/bin/env python3
"""Run exactly three remaining independent pure math candidates. No Cargo/Igata/ordinary execution."""
import argparse,hashlib,json,os,re,subprocess,sys
from pathlib import Path
from guard import Guard,Stop
from gate import parse,sha,require,name_spans,complete
from synthetic import run as synthetic,guard_controls
from failed_diagnostic import compact_failed_diag,aliases,self_test as diagnostic_self_test
ROOT=Path(__file__).resolve().parent
EXPECTED_BASE='92f87565da4154d702a93f49c5d89b627aec5c33e6ad9b94478c7bf844780a31'
EXPECTED_TREE='711091708761e439e38751df75f29d56c89b68e69c53396ae03f7c4361f198f8'
IDS=('resolved-i31','generic-fold','prepaid-fill')
COUNTS=((434,433,10),(6,6,5),(None,194,5))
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
def preflight(base):
    require(git(base,'rev-parse','HEAD')==EXPECTED_BASE and git(base,'rev-parse','HEAD^{tree}')==EXPECTED_TREE,'baseline_identity')
    require(not git(base,'status','--porcelain=v1','--untracked-files=all'),'baseline_dirty')
    manifest=json.loads((ROOT/'materials-sha256.json').read_text())
    allowed_actual={str(p.relative_to(ROOT)) for p in ROOT.rglob('*') if p.is_file()}
    require(allowed_actual==set(manifest)|{'materials-sha256.json'},'material_inventory')
    for rel,h in manifest.items():bound_file(ROOT,rel,h)
    cases=json.loads((ROOT/'cases.json').read_text())
    require(tuple(c['id'] for c in cases)==IDS,'candidate_inventory')
    sources={};all_sources={}
    for c,(exact,minimum,count) in zip(cases,COUNTS):
        require((c['positive_exact'],c['positive_minimum'],len(c['negative_expected']))==(exact,minimum,count),'candidate_scope_count')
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
    require(synthetic_result=={'accepted_synthetic_cases':11,'rejected_adverse_controls':83,'solver_invocations':0,'ordinary_invocations':0},'synthetic_gate')
    controls=guard_controls();require(controls=={'guard_accepts':1,'guard_refusals':12},'guard_synthetic_gate')
    v=version_controls();require(v=={'version_exact_accepts':1,'version_exact_refusals':8},'version_synthetic_gate')
    d=diagnostic_self_test();require(d=={'diagnostic_controls':14,'accepted_proof_results':0},'diagnostic_synthetic_gate')
    return cases,sources,all_sources,{**synthetic_result,**controls,**v,**d}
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
def proof(g,verus,check_tools,c,sources,data,scratch,out,env):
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
        else:
            stage.update(result);stage['accepted']=True;verified=result['verified']
            require(sum(p.stat().st_size for p in out.iterdir() if p.is_file())+len(raw)<=MAX_EVIDENCE,'artifact_size')
            with (out/(c['id']+'-'+mode+'.log')).open('xb') as f:f.write(raw)
        record['stages'][mode]=stage
        compact('STAGE',{'id':c['id'],'mode':mode,**{k:v for k,v in stage.items() if k!='diagnostic'}})
        if 'diagnostic' in stage:compact('DIAGNOSTIC',{'id':c['id'],'mode':mode,**stage['diagnostic']})
        if not stage['accepted']:break
    record['accepted']=set(record['stages'])=={'positive','negative'} and all(s['accepted'] for s in record['stages'].values())
    write_receipt(out,c['id']+'.json',record)
    return record
def main():
    ap=argparse.ArgumentParser();ap.add_argument('--base',type=Path,required=True);ap.add_argument('--scratch',type=Path);ap.add_argument('--out',type=Path);ap.add_argument('--self-test',action='store_true');ns=ap.parse_args()
    cases,sources,all_sources,syn=preflight(ns.base.resolve())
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
            rec=proof(guard,verus,check_tools,c,sources[c['id']],all_sources[c['id']],scratch,out,env)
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
    except (ValueError,OSError,RuntimeError,subprocess.SubprocessError):
        compact('FAILURE',{'complete':False,'status':'pure_math_preflight_failure'})
        raise SystemExit(1)
