#!/usr/bin/env python3
"""New independent S strict diagnostic JSON qualification. No theorem acceptance or negative eligibility."""
import hashlib,importlib.machinery,importlib.util,io,json,os,re,selectors,signal,subprocess,sys,time,unittest
from pathlib import Path

ROOT=Path(__file__).resolve(strict=True).parent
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
VERSION_BANNER=("Verus\n  Version: 0.2026.12.27.fb52791\n  Profile: release\n"
    "  Platform: linux_x86_64\n  Toolchain: 1.100.1-x86_64-unknown-linux-gnu (overridden by environment variable RUSTUP_TOOLCHAIN)\n\n").encode('ascii')
VERSION_BANNER_SHA='924a8098221ad21a36b156cef59f54bb2581dec4996a3c9564cc7daead89a4e0'
FLAGS=('--crate-type','lib','--num-threads','1','--no-cheating','--multiple-errors','10','--output-json','--error-format=json')
SOURCE='wasm_six_call_fixture_math.rs'
NEGATIVE='wasm_six_call_fixture_math_negative.rs'
SINGLE_NEGATIVE='wasm_six_call_fixture_math_single_negative.rs'
SOURCE_PINS={SOURCE:(13043,'3249a351fc2f274a591a274207299b26c02f5ead0c36ebfdef8a3ea83099740a'),
             NEGATIVE:(1700,'f532d1ddfc39dc7c0dcd497e3deffc35d1a20eaeb9d46ed1daf6355248d0a50a'),
             SINGLE_NEGATIVE:(352,'e57f2a7147ddc23b3b85e5b4a69dc72bf8346f30acea5426c3a551bf890dfd7f')}
PRIOR_RECEIPT_SHA='3ca395b68d1f9cd7a03941b45fef9cd5844f938e2fad8ff5c197df0f3dc46cb6'
TEST_METHODS=('test_capture_and_process','test_full_schema_unknown_not_pass','test_func_details_shape_only',
    'test_json_syntax','test_metadata_cap','test_negative_unqualified','test_no_payload_export_and_size',
    'test_official_span_option_shapes','test_official_top_and_child_diagnostic_shapes','test_single_negative_shape_only','test_source_manifest_and_span','test_stderr','test_summary','test_verus_build_info_shape_only')
CORE=frozenset(('README.md','guard.py','qualify_s_json.py','test_qualify_s_json.py','readiness.py','run.py',
    SOURCE+'.in',NEGATIVE+'.in',SINGLE_NEGATIVE+'.in','scope.json'))
class Stop(Exception):pass
GuardStop=Stop  # Replaced only after the exact pinned guard is loaded.
def need(ok,reason):
    if not ok:raise Stop(reason)
def sha(b):return hashlib.sha256(b).hexdigest()
def digest(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def unique(items):
    d=dict(items);need(len(d)==len(items),'duplicate_key');return d
def exact_file(p):
    need(p.is_file() and not p.is_symlink() and p.resolve()==p.absolute(),'file_identity')
    return p
def material(p):
    exact_file(p);need(p.stat().st_size<=2*1024**2,'material_size');return p.read_bytes()
def load(p):return json.loads(material(p),object_pairs_hook=unique)
def compact(tag,obj):
    line=json.dumps(obj,sort_keys=True,separators=(',',':'),ensure_ascii=True)
    need(len(line)<=8192,'compact_bound')
    print(tag+' '+line,flush=True)
def identity():
    core=load(ROOT/'material-core.json');m=load(ROOT/'materials-sha256.json')
    need(set(core)==CORE and set(m)==CORE|{'material-core.json','workflow.yml'} and
         all(core[n]==m[n] for n in core) and
         {p.name for p in ROOT.iterdir()}==set(m)|{'materials-sha256.json'},'material_inventory')
    for n,h in m.items():
        need(type(h) is str and re.fullmatch('[0-9a-f]{64}',h) is not None and
             sha(material(ROOT/n))==h,'material_digest')
    for n,(size,h) in SOURCE_PINS.items():
        b=material(ROOT/(n+'.in'));need(len(b)==size and sha(b)==h,'source_digest')
    prior=material(ROOT.parent/'s-json-rustc-schema-qualification-actual-unaccepted.json')
    need(sha(prior)==PRIOR_RECEIPT_SHA,'prior_qualification_receipt')
    return sha(material(ROOT/'materials-sha256.json'))
def load_exact_module(name):
    need(name not in sys.modules,'module_identity')
    path=exact_file(ROOT/(name+'.py'))
    spec=importlib.util.spec_from_file_location(name,path)
    need(spec is not None and spec.origin==str(path) and
         type(spec.loader) is importlib.machinery.SourceFileLoader,'module_identity')
    module=importlib.util.module_from_spec(spec)
    sys.modules[name]=module
    spec.loader.exec_module(module)
    need(sys.modules.get(name) is module and module.__file__==str(path) and module.__spec__ is spec and spec.origin==str(path),'module_identity')
    return module
def preflight():
    global Guard,GuardStop,qualify,RAW_LIMIT,META_LIMIT,controls,readiness
    need(__debug__ and sys.flags.isolated and sys.flags.no_site and
         sys.flags.dont_write_bytecode and Path(__file__).absolute()==Path(__file__).resolve(strict=True),
         'debug_required')
    # Validate exact directory inventory (including refusal of __pycache__) and every byte
    # before importing any project module, independently of the workflow's pinned core check.
    manifest=identity()
    guard=load_exact_module('guard');q=load_exact_module('qualify_s_json')
    controls=load_exact_module('test_qualify_s_json');readiness=load_exact_module('readiness')
    need(sys.modules.get('guard') is guard and sys.modules.get('qualify_s_json') is q and
        sys.modules.get('test_qualify_s_json') is controls and sys.modules.get('readiness') is readiness,
        'module_identity')
    Guard,GuardStop=guard.Guard,guard.Stop
    qualify,RAW_LIMIT,META_LIMIT=q.qualify,q.RAW_LIMIT,q.META_LIMIT
    need(RAW_LIMIT==262144 and META_LIMIT==4096 and identity()==manifest,'format_caps')
    loader=unittest.TestLoader()
    need(tuple(loader.getTestCaseNames(controls.SyntheticRejectionOnly))==TEST_METHODS,'test_inventory')
    count=0;original=controls.SyntheticRejectionOnly.reject
    def measured(self,receipt,reason):
        nonlocal count
        original(self,receipt,reason)
        count+=1
    controls.SyntheticRejectionOnly.reject=measured
    try:
        suite=loader.loadTestsFromTestCase(controls.SyntheticRejectionOnly)
        stream=io.StringIO()
        result=unittest.TextTestRunner(stream=stream,verbosity=0).run(suite)
        need(result.wasSuccessful() and result.testsRun==14 and count==102 and
            not result.skipped and not result.expectedFailures and not result.unexpectedSuccesses,
            'synthetic_rejections')
    finally:
        controls.SyntheticRejectionOnly.reject=original
    r=readiness.synthetic_controls()
    need(r=={"synthetic_structural_accepts":1,"synthetic_structural_refusals":33,
             "synthetic_budget_accepts":2,"synthetic_budget_refusals":6,
             "synthetic_completion_accepts":1,"synthetic_completion_refusals":25,
             "actual_schema_observation_ready":False,"actual_format_qualification_completed":False,
             "proof_credit":0,"negative_eligible":False},
         'readiness_synthetic')
    need(identity()==manifest,'material_drift_after_synthetic')
    compact('IGATA_S_JSON_STRICT_CATEGORY_PREFLIGHT',{'status':'synthetic_reject_and_readiness_controls_pass','groups':14,
        'refusals':102,'readiness':r,'local_synthetic_executed':False,'proof_credit':0,'negative_eligible':False,
        'manifest_sha256':manifest,'actual_verifier_invocations':0})
    return manifest
def group_exists(pid):
    try:os.killpg(pid,0);return True
    except ProcessLookupError:return False
def cleanup(p):
    # Only the child process group created with start_new_session.
    for sig in (signal.SIGTERM,signal.SIGKILL):
        if group_exists(p.pid):
            try:os.killpg(p.pid,sig)
            except ProcessLookupError:pass
        end=time.monotonic()+3
        while time.monotonic()<end:
            p.poll()
            if not group_exists(p.pid):break
            time.sleep(.05)
        if not group_exists(p.pid):break
    try:p.wait(timeout=1)
    except subprocess.TimeoutExpired:return False
    return not group_exists(p.pid)
def capture(g,argv,cwd,env,timeout):
    # Concurrent, bounded combined capture. Never writes either stream to a file.
    data=[bytearray(),bytearray()];complete=[False,False];limit='none';p=None
    start=time.monotonic()
    try:
        g.check()
        p=subprocess.Popen(argv,cwd=cwd,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,start_new_session=True)
        with selectors.DefaultSelector() as select:
            for i,f in enumerate((p.stdout,p.stderr)):
                os.set_blocking(f.fileno(),False);select.register(f,selectors.EVENT_READ,i)
            while select.get_map() or p.poll() is None:
                g.check()
                remaining=timeout-(time.monotonic()-start)
                if remaining<=0:limit='timeout';break
                for key,_ in select.select(min(.1,remaining)):
                    left=RAW_LIMIT-sum(map(len,data))
                    try:part=os.read(key.fileobj.fileno(),min(65536,left+1))
                    except BlockingIOError:continue
                    if not part:
                        complete[key.data]=True;select.unregister(key.fileobj);continue
                    if len(part)>left:
                        data[key.data].extend(part[:left]);limit='capture';break
                    data[key.data].extend(part)
                if limit!='none':break
            if limit=='none':
                g.check()
                if p.poll() is None or not all(complete) or group_exists(p.pid):limit='capture'
    except GuardStop:limit='guard'
    except (OSError,ValueError,TypeError,RuntimeError):limit='capture'
    finally:
        if p is not None:
            try:
                if not cleanup(p):limit='capture'
            except (OSError,RuntimeError):limit='capture'
            for f in (p.stdout,p.stderr):
                if f is not None:f.close()
    code=p.returncode if p is not None else None
    if limit=='none':
        try:g.check()
        except (GuardStop,OSError,RuntimeError,ValueError):limit='guard'
    need(sum(map(len,data))<=RAW_LIMIT,'capture_bound')
    return {'launched':p is not None,'stdout':bytes(data[0]),'stderr':bytes(data[1]),'stdout_complete':complete[0],
        'stderr_complete':complete[1],'exit_code':code if type(code) is int and code>=0 else None,
        'signal':-code if type(code) is int and code<0 else None,'limit':limit}
def public_capture(r):
    return {'launched':r['launched'],'exit':r['exit_code'],'signal':r['signal'],'limit':r['limit'],
        'stdout':[len(r['stdout']),sha(r['stdout']),r['stdout_complete']],
        'stderr':[len(r['stderr']),sha(r['stderr']),r['stderr_complete']]}
def setup(g,scratch,env):
    def step(name,argv,timeout):
        r=capture(g,argv,scratch,env,timeout)
        compact('IGATA_S_JSON_STRICT_CATEGORY_SETUP',{'stage':name,**public_capture(r)})
        need(r['launched'] and r['limit']=='none' and r['exit_code']==0 and r['signal'] is None and
            r['stdout_complete'] and r['stderr_complete'],'setup_stage')
        return r
    step('rustup',['rustup','toolchain','install',TOOLCHAIN,'--profile','minimal'],360)
    archive=scratch/'verus.zip'
    step('download',['curl','--fail','--show-error','--silent','--location','--proto','=https',
        '--tlsv1.2',BUNDLE,'--output',str(archive)],180)
    need(digest(exact_file(archive))==BUNDLE_SHA,'bundle_digest')
    dest=scratch/'bundle';dest.mkdir()
    step('extract',['unzip','-q',str(archive),'-d',str(dest)],120)
    verus=dest/'verus-x86-linux'
    check_tools(verus)
    v=step('version',[str(verus/'verus'),'--version'],30)
    need(v['stdout']==VERSION_BANNER and v['stderr']==b'' and sha(v['stdout'])==VERSION_BANNER_SHA,'tool_version')
    check_tools(verus)
    return verus
def check_tools(verus):
    for n,h in TOOL_FILES.items():need(digest(exact_file(verus/n))==h,'tool_digest')
def source_check(p,name):
    n,h=SOURCE_PINS[name];b=material(p)
    need(p.name==name and len(b)==n and sha(b)==h,'actual_source_digest')
    return b
def state(p):
    s=p.stat();return (s.st_dev,s.st_ino,s.st_size,s.st_mtime_ns)
def admit(g):
    g.check()
    need(readiness.admit_full_child_budget(g.deadline-time.monotonic()),'full_child_budget')
def execute_case(g,scratch,verus,env,manifest,label,entry,names,mode):
    case=scratch/label;case.mkdir(mode=0o700)
    data={};initial={}
    for name,sid in names.items():
        p=case/name
        with p.open('xb') as f:f.write(material(ROOT/(name+'.in')))
        data[name]=(sid,source_check(p,name));initial[name]=state(p)
    need({q.name for q in case.iterdir()}==set(names),'actual_source_inventory')
    need(entry in names and NEGATIVE not in names,'actual_source_inventory')
    need(identity()==manifest,'material_drift_before_solver')
    check_tools(verus);admit(g)
    r=capture(g,[str(verus/'verus'),*FLAGS,entry],case,env,90)
    # No further invocation is made from this helper.
    binding_ok=True
    try:
        for name,(_,b) in data.items():
            p=case/name
            need(source_check(p,name)==b and state(p)==initial[name],'actual_source_drift')
        check_tools(verus);need(identity()==manifest,'material_drift_after_solver')
    except (Stop,OSError,ValueError):binding_ok=False;r['limit']='guard'
    try:snapshot=g.snapshot()
    except (GuardStop,OSError,RuntimeError,ValueError):
        snapshot=None;binding_ok=False;r['limit']='guard'
    q=qualify(mode,r['stdout'],r['stderr'],stdout_complete=r['stdout_complete'],
        stderr_complete=r['stderr_complete'],exit_code=r['exit_code'],signal=r['signal'],
        limit=r['limit'],source_map=data)
    need(q['status']=='stopped' and type(q['proof_credit']) is int and q['proof_credit']==0 and
         q['negative_eligible'] is False,'no_credit')
    status=('qualification_not_launched_unaccepted' if not r['launched'] else
        'qualification_capture_limited_unaccepted' if r['limit']!='none' or not
          (r['stdout_complete'] and r['stderr_complete']) else 'qualification_observed_unaccepted')
    if snapshot is not None:
        snapshot={k:snapshot[k] for k in ('minimum_free','minimum_ram','peak_growth')} | {
            'oom_counters_unchanged':True}
    return {'status':status,'proof_credit':0,'negative_eligible':False,
        'source_sha256_by_id':{str(sid):sha(b) for sid,b in data.values()},
        'manifest_sha256':manifest,'capture':public_capture(r),'qualification':q,
        'resource_snapshot':snapshot,'exact_actual_binding':binding_ok}
def run(scratch,manifest):
    scratch.mkdir(mode=0o700,parents=False,exist_ok=False)
    need(scratch.resolve()==scratch.absolute() and scratch.is_dir() and not scratch.is_symlink(),'scratch_identity')
    g=Guard(scratch)
    for n in ('tmp','cargo'): (scratch/n).mkdir()
    env={**os.environ,'RUSTUP_HOME':str(scratch/'rustup'),'RUSTUP_TOOLCHAIN':TOOLCHAIN,
        'CARGO_HOME':str(scratch/'cargo'),'TMPDIR':str(scratch/'tmp'),'TMP':str(scratch/'tmp'),'TEMP':str(scratch/'tmp'),
        'CARGO_NET_OFFLINE':'true','PYTHONDONTWRITEBYTECODE':'1','PYTHONOPTIMIZE':'0','NO_COLOR':'1','TERM':'dumb'}
    verus=setup(g,scratch,env)
    need(identity()==manifest,'material_drift_after_setup')
    positive=execute_case(g,scratch,verus,env,manifest,'positive-case',SOURCE,{SOURCE:1},'positive')
    # Only actual postchecked binding + the exact structural predicate; never acceptance or eligibility.
    ready=readiness.check(positive['capture'],positive['qualification'],positive['exact_actual_binding'])
    compact('IGATA_S_JSON_STRICT_CATEGORY_POSITIVE',{**positive,'positive_invocations':int(positive['capture']['launched']),
        'negative_invocations':0,'schema_observation_ready':ready})
    if not ready:
        compact('IGATA_S_JSON_STRICT_CATEGORY_FINAL',{'status':'format_qualification_incomplete',
            'format_qualification_completed':False,'proof_credit':0,'negative_eligible':False,
            'intended_postcondition_accepted':False,'positive_invocations':int(positive['capture']['launched']),
            'negative_invocations':0,'reason':'positive_not_schema_ready','manifest_sha256':manifest})
        return 1
    admit(g);need(identity()==manifest,'material_drift_before_negative');check_tools(verus)
    negative=execute_case(g,scratch,verus,env,manifest,'negative-single-case',SINGLE_NEGATIVE,
        {SOURCE:1,SINGLE_NEGATIVE:3},'negative_single')
    q=negative['qualification']
    # Fixed prior structural comparison; never semantic error/primary attribution.
    prior_shape=(negative['exact_actual_binding'] is True and
        readiness.equal(q.get('summary'),[7,1,True,False,True,False]) and
        readiness.equal(q.get('root_shape'),[[6,6,0,6],0]) and
        readiness.equal(q.get('func_details_shape'),{'entries':53,'observed_entries':53,
            'exact_value_shapes':53,'unknown_fields':0,'note_counts':[0,0],'scan_complete':True}))
    negative_complete=readiness.check_negative(negative['capture'],q,negative['exact_actual_binding'])
    compact('IGATA_S_JSON_STRICT_CATEGORY_NEGATIVE',{**negative,'positive_invocations':1,
        'negative_invocations':int(negative['capture']['launched']),'schema_observation_ready_from_positive':True,
        'prior_negative_structure_matches':prior_shape,'intended_postcondition_accepted':False,
        'negative_format_observation_exact':negative_complete})
    # This is a separately named diagnostic-only check, not the original proof or ordinary gate.
    # A green result requires every actual bound observation exactly; no unconditional success.
    source_ok=(positive['source_sha256_by_id']=={'1':SOURCE_PINS[SOURCE][1]} and
        negative['source_sha256_by_id']=={'1':SOURCE_PINS[SOURCE][1],'3':SOURCE_PINS[SINGLE_NEGATIVE][1]})
    complete=(ready is True and negative_complete is True and prior_shape is True and source_ok and
        positive['capture']['launched'] is True and negative['capture']['launched'] is True and
        positive['resource_snapshot'] is not None and negative['resource_snapshot'] is not None)
    g.check();check_tools(verus);need(identity()==manifest,'material_drift_after_solver')
    compact('IGATA_S_JSON_STRICT_CATEGORY_FINAL',{
        'status':'format_only_qualification_completed' if complete else 'format_qualification_incomplete',
        'format_qualification_completed':complete,'proof_credit':0,'negative_eligible':False,
        'intended_postcondition_accepted':False,'positive_invocations':1,
        'negative_invocations':int(negative['capture']['launched']),
        'reason':'exact_bound_format_only_observations' if complete else 'negative_observation_unqualified',
        'manifest_sha256':manifest})
    return 0 if complete else 1
if __name__=='__main__':
    try:
        need(len(sys.argv)==2,'argv')
        scratch=Path(sys.argv[1])
        parent=Path(os.environ['RUNNER_TEMP']).resolve(strict=True)
        need(scratch.is_absolute() and scratch.parent==parent and scratch.name=='s-json-strict-category-qualification-scratch','scratch_scope')
        manifest=preflight()
        raise SystemExit(run(scratch,manifest))
    except (Stop,GuardStop,OSError,TypeError,ValueError,RuntimeError,KeyError,AssertionError) as exc:
        allowed=('argv','scratch_scope','debug_required','material_inventory','material_digest','source_digest',
                'format_caps','test_inventory','synthetic_rejections','material_drift_after_synthetic','scratch_identity',
                'setup_stage','bundle_digest','tool_digest','tool_version','material_drift_after_setup','positive_only_inventory',
                'actual_source_digest','actual_source_drift','material_drift_after_solver','no_credit','capture_bound',
                'file_identity','material_size','duplicate_key','resource_or_deadline','compact_bound','module_identity',
                'actual_source_inventory','material_drift_before_solver','material_drift_before_negative',
                'prior_qualification_receipt','readiness_synthetic','full_child_budget')
        reason=exc.args[0] if len(exc.args)==1 and type(exc.args[0]) is str and exc.args[0] in allowed else 'unclassified'
        compact('IGATA_S_JSON_STRICT_CATEGORY_STOP',{'status':'stopped_unaccepted','reason':reason,
            'proof_credit':0,'negative_eligible':False,'invocation_total_unknown_if_no_stage_receipt':True})
        raise SystemExit(1)
