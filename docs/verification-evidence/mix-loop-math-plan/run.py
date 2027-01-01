#!/usr/bin/env python3
"""One independent Mix mathematical source model; no Cargo/Igata/native execution."""
import hashlib,importlib.machinery,importlib.util,json,os,re,selectors,signal,subprocess,sys,time
from pathlib import Path

ROOT=Path(__file__).resolve(strict=True).parent
EXPECTED_BASE='5b46fb981948ccc70f4c977492e6a9b0cbb7ac8d6f757acfb82278f0c52d00b7'
EXPECTED_TREE='69fdea9cadacaf19b67a9ef54a5e4123b2460719f5a51e455ff372aca0cefdf9'
P='wasm_mix_loop.rs';N='wasm_mix_loop_negative.rs';CORE='wasm_semantics.rs'
PINS={
 P:(16677,'a377980f696f065bf371520656a377e8fbdb977cd76fbca15709ec63648dfa63'),
 N:(3390,'8dfda3d5f767b5f81b48d6af503c8087d3b075db067c22bd907a84383dba080d'),
 CORE:(171353,'2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076')}
WAT=(431,'9524beaa0e3887174ade563d3ee73fe9c2e728b75e838dc95d745f7080c60098')
EXPECTED_CASE={"id":"mix-loop","positive_name":"wasm_mix_loop.rs","negative_name":"wasm_mix_loop_negative.rs","positive_sha256":"a377980f696f065bf371520656a377e8fbdb977cd76fbca15709ec63648dfa63","negative_sha256":"8dfda3d5f767b5f81b48d6af503c8087d3b075db067c22bd907a84383dba080d","positive_bytes":16677,"negative_bytes":3390,"positive_exact":175,"positive_minimum":175,"negative_expected":[{"function":"incorrect_mix_uses_decremented_counter","line":16,"column":13},{"function":"incorrect_mix_rotates_six","line":24,"column":13},{"function":"incorrect_mix_omits_multiplier","line":32,"column":13},{"function":"incorrect_mix_backedge_pc","line":40,"column":13},{"function":"incorrect_mix_tee_keeps_old_counter","line":49,"column":13},{"function":"incorrect_mix_bound_returns_before_end","line":58,"column":13},{"function":"incorrect_mix_zero_counter_skips_body","line":67,"column":13},{"function":"incorrect_mix_changes_memory","line":76,"column":13},{"function":"incorrect_mix_changes_global","line":85,"column":13}],"dependencies":[{"path":"verification/wasm_semantics.rs","bytes":171353,"sha256":"2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076"}],"source_anchors":[{"path":"tests/fixtures/mix.wat","bytes":431,"sha256":"9524beaa0e3887174ade563d3ee73fe9c2e728b75e838dc95d745f7080c60098"}],"known_note_templates":[],"scope":"Independent explicitly resolved Mix CFG, post-tested unsigned nonzero counter prefix and result, full abstract Store preservation, 13*n+2 source model steps only. Zero counter first round wrap, not full theorem. No actual decoder, compiler/emitter, native runtime, validation, fuel or performance claim."}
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
FLAGS=('--crate-type','lib','--num-threads','1','--no-cheating','--multiple-errors','10')
PROOF_CAP=90
FINAL_RESERVE=30
CAP=256*1024
RECEIPT_CAP=8192
CORE_FILES=frozenset(('README.md','cases.json','gate.py','guard.py','synthetic.py','controls.py','run.py',P+'.in',N+'.in'))
PARSER_REASONS=frozenset(('mode','unpublishable_raw','non_ascii_or_control','warning_limit_or_recommendation',
    'negative_source_hash','negative_source_names_and_spans','summary_cardinality','obligation_count',
    'exit_error_count','cross_count','terminal_footer','unrelated_diagnostic','primary_location','wrong_file',
    'wrong_source_span','wrong_postcondition_or_function','wrong_source_excerpt','wrong_printed_function',
    'unknown_diagnostic_line','timing_location','unknown_timing_body','unknown_or_duplicate_note',
    'unpaired_timing','incomplete_inherited_notes','missing_duplicate_negative','missing_ensures'))
class Stop(Exception):pass
GuardStop=Stop
def need(ok,reason):
    if not ok:raise Stop(reason)
def sha(b):return hashlib.sha256(b).hexdigest()
def digest_file(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def unique(items):
    d=dict(items);need(len(d)==len(items),'duplicate_key');return d
def exact_file(p):
    need(p.is_file() and not p.is_symlink() and p.resolve(strict=True)==p.absolute(),'regular_identity')
    return p
def material(p):
    exact_file(p);need(p.stat().st_size<=2*1024**2,'material_size');return p.read_bytes()
def load(p):return json.loads(material(p),object_pairs_hook=unique)
def pinned(p,pin):
    b=material(p);need(len(b)==pin[0] and sha(b)==pin[1],'source_pin');return b
def identity():
    m=load(ROOT/'materials-sha256.json');core=load(ROOT/'material-core.json')
    need(set(core)==CORE_FILES and set(m)==CORE_FILES|{'material-core.json','workflow.yml'} and
         set(p.name for p in ROOT.iterdir())==set(m)|{'materials-sha256.json'},'material_inventory')
    need(all(core[k]==m[k] for k in CORE_FILES),'core_manifest')
    for k,h in m.items():
        need(type(h) is str and re.fullmatch('[0-9a-f]{64}',h) is not None and sha(material(ROOT/k))==h,
             'material_digest')
    return sha(material(ROOT/'materials-sha256.json'))
def module(name):
    need(name not in sys.modules,'module_identity')
    path=exact_file(ROOT/(name+'.py'))
    spec=importlib.util.spec_from_file_location(name,path)
    need(spec is not None and spec.origin==str(path) and
         type(spec.loader) is importlib.machinery.SourceFileLoader,'module_identity')
    result=importlib.util.module_from_spec(spec);sys.modules[name]=result;spec.loader.exec_module(result)
    need(sys.modules[name] is result and result.__file__==str(path) and result.__spec__ is spec and
         spec.origin==str(path),'module_identity')
    return result
def compact(tag,obj):
    b=json.dumps(obj,sort_keys=True,separators=(',',':'),ensure_ascii=True)
    need(len(b.encode('ascii'))<=4096,'compact_bound')
    print('IGATA_MIX_MATH_'+tag+' '+b,flush=True)
def state(p):
    st=exact_file(p).stat();return (st.st_dev,st.st_ino,st.st_size,st.st_mtime_ns)
def group_absent(pid):
    try:os.killpg(pid,0)
    except ProcessLookupError:return True
    except OSError:return False
    return False
def stop_owned(p,deadline):
    # Never signal after the leader has been reaped or if ownership is ambiguous.
    # Cleanup waits use only the original child's remaining deadline. At expiry
    # only a verified still-unreaped group may receive one immediate kill; an
    # unobserved terminal/quiescent condition stays refused, not waited past cap.
    for sig in (signal.SIGTERM,signal.SIGKILL):
        if p.poll() is not None:break
        left=deadline-time.monotonic()
        chosen=signal.SIGKILL if left<=0 else sig
        try:
            if os.getpgid(p.pid)!=p.pid:return False
            os.killpg(p.pid,chosen)
        except OSError:return False
        left=deadline-time.monotonic()
        if left<=0:
            p.poll()
            break
        try:p.wait(timeout=min(3,left));break
        except subprocess.TimeoutExpired:pass
    return (time.monotonic()<=deadline and p.returncode is not None and group_absent(p.pid))
def capture(g,argv,cwd,env,timeout):
    # New Mix-only merged pipe capture. EOF is observed separately from the
    # leader's exit. No raw stream is persisted or printed. The checked group
    # is the owned child session, not proof of arbitrary escaped descendants.
    raw=bytearray();eof=False;limit='none';p=None;quiescent=False;start=time.monotonic()
    try:
        g.check()
        p=subprocess.Popen(argv,cwd=cwd,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,
                           start_new_session=True)
        with selectors.DefaultSelector() as sel:
            os.set_blocking(p.stdout.fileno(),False);sel.register(p.stdout,selectors.EVENT_READ)
            while not eof:
                g.check();remaining=timeout-(time.monotonic()-start)
                if remaining<=0:limit='timeout';break
                for key,_ in sel.select(min(.2,remaining)):
                    left=CAP-len(raw)
                    try:chunk=os.read(key.fileobj.fileno(),min(65536,left+1))
                    except BlockingIOError:continue
                    if not chunk:
                        eof=True;sel.unregister(key.fileobj);break
                    if len(chunk)>left:
                        raw.extend(chunk[:left]);limit='capture';break
                    raw.extend(chunk)
                if limit!='none':break
        while limit=='none' and p.returncode is None:
            g.check();remaining=timeout-(time.monotonic()-start)
            if remaining<=0:limit='timeout';break
            try:p.wait(timeout=min(.1,remaining))
            except subprocess.TimeoutExpired:continue
        if limit=='none':
            g.check()
            if time.monotonic()-start>timeout:limit='timeout'
            elif not eof or p.returncode is None:limit='capture'
            elif not group_absent(p.pid):limit='ownership'
            else:quiescent=True
    except GuardStop:limit='guard'
    except (OSError,ValueError,RuntimeError,TypeError):limit='capture'
    finally:
        if p is not None:
            if limit!='none':
                try:quiescent=stop_owned(p,start+timeout)
                except (OSError,RuntimeError):quiescent=False
            if p.stdout is not None:p.stdout.close()
    if limit=='none':
        try:g.check()
        except (GuardStop,OSError,RuntimeError,ValueError):limit='guard'
    need(len(raw)<=CAP,'capture_bound')
    return {'launched':p is not None,'eof':eof,'quiescent':quiescent,
            'exit':p.returncode if p is not None else None,'limit':limit,'raw':bytes(raw)}
def public_capture(r):
    return {'launched':r['launched'],'eof':r['eof'],'quiescent':r['quiescent'],
            'exit':r['exit'],'limit':r['limit'],'received_bytes':len(r['raw']),
            'received_sha256':sha(r['raw'])}
def require_capture(r,exit_code,reason):
    need(controls.admitted(r,exit_code),reason)
    return r['raw']
def reserve(g,seconds):
    g.check()
    need(g.deadline-time.monotonic()>=seconds,'remaining_budget')
def baseline(g,base,scratch,env):
    r=capture(g,['git','-C',str(base),'rev-parse','HEAD'],scratch,env,10)
    need(require_capture(r,0,'baseline_capture')==(EXPECTED_BASE+'\n').encode('ascii'),'baseline_identity')
    r=capture(g,['git','-C',str(base),'rev-parse','HEAD^{tree}'],scratch,env,10)
    need(require_capture(r,0,'baseline_capture')==(EXPECTED_TREE+'\n').encode('ascii'),'baseline_identity')
    r=capture(g,['git','-C',str(base),'status','--porcelain=v1','--untracked-files=all'],scratch,env,10)
    need(require_capture(r,0,'baseline_capture')==b'','baseline_dirty')
    return {CORE:pinned(base/'verification'/CORE,PINS[CORE]),
            'anchor':pinned(base/'tests/fixtures/mix.wat',WAT)}
def validate_version(raw):
    need(type(raw) is bytes and raw==VERSION_BANNER and sha(raw)==VERSION_BANNER_SHA,'version_banner')
def version_controls():
    validate_version(VERSION_BANNER)
    bads=[VERSION_BANNER.replace(b'  Version:',b'Version:'),VERSION_BANNER.replace(b'fb52791',b'0000000'),
        VERSION_BANNER.replace(b'Profile: release',b'Profile: debug'),
        VERSION_BANNER.replace(b'linux_x86_64',b'linux_aarch64'),
        VERSION_BANNER.replace(TOOLCHAIN.encode(),b'1.101.0-x86_64-unknown-linux-gnu'),
        VERSION_BANNER+b'unknown\n',VERSION_BANNER.rstrip(),VERSION_BANNER.replace(b'Verus\n',b'Wrong\n')]
    for raw in bads:
        try:validate_version(raw)
        except Stop as e:need(e.args==('version_banner',),'version_control_reason')
        else:raise Stop('version_control')
    return {'version_accepts':1,'version_refusals':8}
def setup(g,scratch,env):
    def run(name,argv,timeout):
        reserve(g,timeout+FINAL_RESERVE)
        r=capture(g,argv,scratch,env,timeout)
        compact('SETUP',{'stage':name,**public_capture(r)})
        return require_capture(r,0,'setup_capture')
    run('rustup',['rustup','toolchain','install',TOOLCHAIN,'--profile','minimal'],360)
    archive=scratch/'verus.zip'
    run('download',['curl','--fail','--show-error','--silent','--location','--proto','=https',
        '--tlsv1.2',BUNDLE,'--output',str(archive)],180)
    need(digest_file(exact_file(archive))==BUNDLE_SHA,'bundle_digest')
    dest=scratch/'bundle';dest.mkdir()
    run('extract',['unzip','-q',str(archive),'-d',str(dest)],120)
    verus=dest/'verus-x86-linux'
    check_tools(g,verus)
    validate_version(run('version',[str(verus/'verus'),'--version'],30))
    check_tools(g,verus)
    return verus
def check_tools(g,verus):
    for name,h in TOOL_FILES.items():need(digest_file(exact_file(verus/name))==h,'tool_digest')
    g.check()
def seal_receipt(out,name,obj):
    raw=(json.dumps(obj,sort_keys=True,separators=(',',':'),ensure_ascii=True)+'\n').encode('ascii')
    need(0<len(raw)<=RECEIPT_CAP,'receipt_bound')
    p=out/name
    need(not p.exists() and not p.is_symlink(),'receipt_path')
    with p.open('xb') as f:
        need(f.write(raw)==len(raw),'receipt_write');f.flush();os.fsync(f.fileno())
        written=os.fstat(f.fileno())
    directory=os.open(out,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
    try:os.fsync(directory)
    finally:os.close(directory)
    before=state(p)
    need(before==(written.st_dev,written.st_ino,written.st_size,written.st_mtime_ns),'receipt_identity')
    with p.open('rb') as f:observed=f.read(RECEIPT_CAP+1)
    need(state(p)==before and observed==raw and sha(observed)==sha(raw),'receipt_readback')
    return {'bytes':len(raw),'sha256':sha(raw),'exact_readback':True}
def proof_identity(g,case,data,initial,verus,manifest,base):
    need({p.name for p in case.iterdir()}==set(data),'proof_inventory')
    for name,b in data.items():
        need(pinned(case/name,PINS[name])==b and state(case/name)==initial[name],'proof_source_drift')
    need(pinned(base/'verification'/CORE,PINS[CORE])==data[CORE],'dependency_drift')
    pinned(base/'tests/fixtures/mix.wat',WAT)
    check_tools(g,verus)
    need(identity()==manifest,'material_drift')
    g.check()
def run(base,scratch,manifest):
    scratch.mkdir(mode=0o700,exist_ok=False)
    need(scratch.resolve(strict=True)==scratch.absolute() and not scratch.is_symlink(),'scratch_identity')
    g=Guard(scratch)
    for dirname in ('tmp','cargo','evidence'):(scratch/dirname).mkdir(mode=0o700)
    env={**os.environ,'RUSTUP_HOME':str(scratch/'rustup'),'RUSTUP_TOOLCHAIN':TOOLCHAIN,
        'CARGO_HOME':str(scratch/'cargo'),'TMPDIR':str(scratch/'tmp'),'TMP':str(scratch/'tmp'),
        'TEMP':str(scratch/'tmp'),'CARGO_NET_OFFLINE':'true','PYTHONDONTWRITEBYTECODE':'1',
        'PYTHONOPTIMIZE':'0','NO_COLOR':'1','TERM':'dumb'}
    b=baseline(g,base,scratch,env)
    data={P:pinned(ROOT/(P+'.in'),PINS[P]),N:pinned(ROOT/(N+'.in'),PINS[N]),CORE:b[CORE]}
    sources={k:v.decode('ascii','strict') for k,v in data.items()}
    cases=load(ROOT/'cases.json');need(cases==[EXPECTED_CASE],'case_inventory')
    c=cases[0]
    need(gate.name_spans(sources[N])==c['negative_expected'],'negative_identity')
    syn=synthetic.run(cases,{'mix-loop':sources[N]})
    need(syn=={'accepted_synthetic_cases':3,'rejected_adverse_controls':27,
               'solver_invocations':0,'ordinary_invocations':0},'synthetic_gate')
    guard_syn=synthetic.guard_controls();need(guard_syn=={'guard_accepts':1,'guard_refusals':12},'guard_controls')
    fixed_syn=controls.run(sources[P],sources[N],sources[CORE])
    need(fixed_syn=={'import_accepts':1,'import_refusals':9,'capture_accepts':3,'capture_refusals':14,
             'actual_invocations':0,'accepted_proof_results':0},'scope_controls')
    v=version_controls()
    need(v=={'version_accepts':1,'version_refusals':8} and identity()==manifest,'preflight_identity')
    compact('PREFLIGHT',{'baseline':EXPECTED_BASE,'tree':EXPECTED_TREE,'manifest_sha256':manifest,
        'synthetic':{**syn,**guard_syn,**fixed_syn,**v},'local_synthetic_executed':False,
        'actual_solver_invocations':0,'candidate_adopted':False})
    verus=setup(g,scratch,env)
    case=scratch/'mix-loop';case.mkdir(mode=0o700)
    for name,b in data.items():
        with (case/name).open('xb') as f:need(f.write(b)==len(b),'source_write')
    initial={k:state(case/k) for k in data}
    evidence=scratch/'evidence';accepted={};stages={};verified=None
    for mode,name in (('positive',P),('negative',N)):
        proof_identity(g,case,data,initial,verus,manifest,base)
        reserve(g,PROOF_CAP+FINAL_RESERVE+(PROOF_CAP if mode=='positive' else 0))
        r=capture(g,[str(verus/'verus'),*FLAGS,name],case,env,PROOF_CAP)
        stage={'mode':mode,'capture':public_capture(r),'accepted':False,
               'source_sha256':{k:sha(v) for k,v in data.items()}}
        try:proof_identity(g,case,data,initial,verus,manifest,base)
        except (Stop,GuardStop,OSError,ValueError,RuntimeError):
            stage['reason']='post_source_tool_or_guard_refused';compact('STAGE',stage)
            raise Stop('post_source_tool_or_guard_refused')
        if not controls.admitted(r,0 if mode=='positive' else 1):
            stage['reason']='capture_or_process_unqualified'
        else:
            try:
                result=gate.parse(c,mode,r['exit'],r['raw'],sources[N],verified)
                need(result['verified']==175 and result['note_count']==0 and
                     result['errors']==(0 if mode=='positive' else 9),'strict_result')
            except (Stop,ValueError,UnicodeError) as exc:
                stage['reason']=exc.args[0] if len(exc.args)==1 and exc.args[0] in PARSER_REASONS else 'strict_gate_refused'
            else:
                stage['accepted']=True;stage['strict_result']=result;verified=result['verified']
        stage['receipt']=seal_receipt(evidence,mode+'.json',stage)
        stages[mode]=stage;accepted[mode]=stage['accepted']
        compact('STAGE',stage)
        if not stage['accepted']:break
    complete=gate.complete(cases,{'mix-loop':list(accepted)==['positive','negative'] and all(accepted.values())})
    if complete:
        proof_identity(g,case,data,initial,verus,manifest,base)
        baseline(g,base,scratch,env)
        check_tools(g,verus);need(identity()==manifest,'material_final');g.check()
    result={'status':'mix_model_verified' if complete else 'mix_model_unaccepted','complete':complete,
        'proof_credit':14 if complete else 0,'imported_obligations':161 if complete else 0,
        'expected_total_verified':175,'intended_rejections':9 if complete else 0,
        'accepted_stages':accepted,'candidate_adopted':False,'native_or_fuel_refinement':False,
        'manifest_sha256':manifest,'baseline':EXPECTED_BASE,'tree':EXPECTED_TREE}
    if complete:
        snap=g.snapshot()
        result['resource']={k:snap[k] for k in ('minimum_free','minimum_ram','peak_growth')}|{'oom_unchanged':True}
        provisional={'kind':'mix_model_complete_candidate','positive':stages['positive'],'negative':stages['negative'],
            'result_if_final_marker_and_provider_success':result,'proof_credit':0,'candidate_adopted':False}
        receipt=seal_receipt(evidence,'completion.json',provisional)
        proof_identity(g,case,data,initial,verus,manifest,base)
        g.check();result['actual_pair_receipt']=receipt
    compact('COMPLETE',result)
    return 0 if complete else 1
def main():
    global gate,Guard,GuardStop,synthetic,controls
    need(__debug__ and sys.flags.isolated and sys.flags.no_site and sys.flags.dont_write_bytecode,
         'isolated_preflight')
    need(os.environ.get('GITHUB_ACTIONS')=='true' and os.environ.get('RUNNER_OS')=='Linux' and
         len(sys.argv)==3,'hosted_only')
    workspace=Path(os.environ['GITHUB_WORKSPACE']).resolve(strict=True)
    base=Path(sys.argv[1]).absolute();scratch=Path(sys.argv[2])
    temp=Path(os.environ['RUNNER_TEMP']).resolve(strict=True)
    need(base==workspace/'pinned-base' and base.resolve(strict=True)==base and not base.is_symlink() and
         scratch.is_absolute() and scratch.parent==temp and scratch.name=='mix-loop-math-scratch' and
         not scratch.exists() and not scratch.is_symlink(),'owned_paths')
    manifest=identity()
    gate=module('gate');guard=module('guard');synthetic=module('synthetic');controls=module('controls')
    need(synthetic.parse is gate.parse and controls.require is gate.require and guard.MAX_LOG==CAP and
         identity()==manifest,'module_binding')
    Guard,GuardStop=guard.Guard,guard.Stop
    return run(base,scratch,manifest)
if __name__=='__main__':
    try:raise SystemExit(main())
    except (Stop,GuardStop,OSError,ValueError,UnicodeError,RuntimeError,TypeError,KeyError,AssertionError,
            subprocess.SubprocessError) as exc:
        allowed=('isolated_preflight','hosted_only','owned_paths','material_inventory','core_manifest',
            'material_digest','material_size','regular_identity','source_pin','module_identity','module_binding',
            'duplicate_key','scratch_identity','baseline_capture','baseline_identity','baseline_dirty',
            'case_inventory','negative_identity','synthetic_gate','guard_controls','scope_controls',
            'version_control','version_control_reason','preflight_identity','remaining_budget','capture_bound',
            'setup_capture','bundle_digest','tool_digest','version_banner','source_write','proof_inventory',
            'proof_source_drift','dependency_drift','material_drift','resource_or_deadline','post_source_tool_or_guard_refused','receipt_bound',
            'receipt_path','receipt_write','receipt_identity','receipt_readback','material_final','compact_bound')
        reason=exc.args[0] if len(exc.args)==1 and type(exc.args[0]) is str and exc.args[0] in allowed else 'unclassified'
        compact('STOP',{'status':'mix_model_unaccepted','complete':False,'proof_credit':0,'reason':reason,
                        'candidate_adopted':False,'actual_count_unknown_if_no_stage_record':True})
        raise SystemExit(1)
