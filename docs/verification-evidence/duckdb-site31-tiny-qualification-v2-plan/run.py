#!/usr/bin/env python3
"""Tiny-only site31 result qualification. No official constructor launch."""
import argparse,contextlib,hashlib,importlib.util,json,os,re,shutil,subprocess,sys
from pathlib import Path
import site31_gate as gate
import site31_guard as strict
import site31_render as render
MATERIAL=Path(__file__).resolve().parent
CONTROL=MATERIAL.parents[2]
OBSERVER=CONTROL/'docs/verification-evidence/duckdb-execute-observer-wiring'
OLD_TINY=CONTROL/'docs/verification-evidence/duckdb-tiny-localization-plan'
SAME_HELPER=CONTROL/'docs/verification-evidence/duckdb-constructors-opt-s-localized-plan'
TEST='site31-companion'
SOURCE='a8850b26626e5afe6c6f59e39415cdbf00628122fe256cd08068c9a2e955f7f5'
MOLD='mold 2.30.0'
STAGES=frozenset(('entry','preflight','setup','original-eight','same-helper','apt-index','apt-tools','rust-install','rust-default','rust-version','mold-version','node-version','cargo-fetch','companion-generate','companion-lock','companion-metadata','companion-build','companion-build-identity','companion-list','companion-list-inventory','site31_bulk_empty','site31_pair_nonempty','site31_indirect_err','companion-marker-identity','final-identity'))
CURRENT_STAGE='entry'
def mark(name):
    global CURRENT_STAGE
    require(name in STAGES,'stage_enum');CURRENT_STAGE=name
def require(ok,reason):
    if not ok:raise ValueError(reason)
def digest(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def put(path,obj):
    with path.open('x') as f:json.dump(obj,f,sort_keys=True,indent=2);f.write('\n')
def load(path):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size<=8*1024**2,'receipt_type_bound')
    return json.loads(path.read_text())
def emit(tag,obj):
    data=json.dumps(obj,sort_keys=True,separators=(',',':'))
    line='IGATA_SITE31_'+tag+' '+data
    require(len(line.encode())+1<=8192,'compact_bound')
    print(line,flush=True)
def checked(root,rel,sha):
    p=root/rel
    require(p.is_file() and not p.is_symlink() and p.resolve()==p and p.resolve().is_relative_to(root) and digest(p)==sha,'pinned_file')
def materials(source):
    manifest=load(MATERIAL/'materials-sha256.json')
    actual={p.name for p in MATERIAL.iterdir()}
    require(set(manifest)==actual-{'materials-sha256.json'} and len(manifest)==11,'material_inventory')
    require(all(re.fullmatch(r'[0-9a-f]{64}',v) for v in manifest.values()),'material_digest_shape')
    for n,h in manifest.items():checked(MATERIAL,n,h)
    pins=load(MATERIAL/'source-pins.json')
    require(pins['source_revision']==SOURCE and subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip()==SOURCE and subprocess.check_output(['git','-C',str(source),'status','--porcelain','--untracked-files=no'],text=True)=='','source_revision')
    require(len(pins['source_files'])==15 and len(pins['control_files'])==27,'input_inventory')
    for n,h in pins['source_files'].items():checked(source,n,h)
    for n,h in pins['control_files'].items():checked(CONTROL,n,h)
    require(digest(source/'tests/guests/control.wat')=='ff4d207fff9b76dbc7b9986f4ce44e368a2d527f65ad12cbd5958a56396dcd47','exact_control_fixture')
    return digest(MATERIAL/'materials-sha256.json')
def module(path,name):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def dependencies():
    sys.path.insert(0,str(OBSERVER));sys.path.insert(0,str(SAME_HELPER))
    td=module(OBSERVER/'tiny_driver.py','site31_historical_tiny_driver')
    import tiny_probe, localization_gate, instrument
    require(Path(tiny_probe.__file__).resolve()==SAME_HELPER/'tiny_probe.py' and Path(localization_gate.__file__).resolve()==SAME_HELPER/'localization_gate.py' and Path(instrument.__file__).resolve()==SAME_HELPER/'instrument.py','exact_tiny_helper_module')
    return td,tiny_probe
def env_setup(root):
    os.environ.update(TMPDIR=str(root/'tmp'),TMP=str(root/'tmp'),TEMP=str(root/'tmp'),
                      CARGO_HOME=str(root/'cargo-home'),RUSTUP_HOME=str(root/'rustup-home'),PYTHONDONTWRITEBYTECODE='1')
def preflight(source,root):
    mark('preflight')
    require(not root.exists() and root.parent.resolve()==root.parent,'fresh_owned')
    root.mkdir();baseline=strict.initialize(root);put(root/'baseline.json',baseline)
    for n in ('tmp','cargo-home','rustup-home','private','public'): (root/n).mkdir()
    env_setup(root);guard=strict.Guard(root,source,baseline);manifest=materials(source)
    scripts=[
       ('original-profile',[sys.executable,'-B',str(CONTROL/'scripts/workloads/test-duckdb-constructors-opt-s.py')]),
       ('original-wiring',[sys.executable,'-B',str(OBSERVER/'test_wiring.py'),str(source/'scripts/workloads/duckdb-constructor-check.py'),str(CONTROL/'scripts/workloads/duckdb-constructors-opt-s.py')]),
       ('old-tiny',[sys.executable,'-B',str(OLD_TINY/'test_materials.py'),str(CONTROL)]),
       ('site31-materials',[sys.executable,'-B',str(MATERIAL/'test_site31_materials.py')]),
       ('site31-guard',[sys.executable,'-B',str(MATERIAL/'test_site31_guard.py')])]
    checks=[]
    for name,argv in scripts:
        guard.sample()
        p=subprocess.run(argv,cwd=CONTROL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=min(60,guard.remaining()-1))
        require(len(p.stdout)<=65536 and len(p.stderr)<=65536,'synthetic_output_bound')
        private=root/'private'
        (private/(name+'.stdout')).write_bytes(p.stdout);(private/(name+'.stderr')).write_bytes(p.stderr)
        require(p.returncode==0,'synthetic_gate')
        checks.append({'name':name,'exit':p.returncode,'stdout_sha256':gate.sha(p.stdout),'stderr_sha256':gate.sha(p.stderr)})
        if name=='site31-materials':
            rows=[x for x in p.stdout.splitlines() if x.startswith(b'IGATA_SITE31_SYNTHETIC ')]
            require(len(rows)==1 and json.loads(rows[0].split(b' ',1)[1])=={'accepted':9,'refused':34,'identity_accepted':2,'identity_refused':19,'trap_variants':27,'actual_invokes':0,'actual_giant':False},'site31_synthetic_shape')
        if name=='site31-guard':
            rows=[x for x in p.stdout.splitlines() if x.startswith(b'IGATA_SITE31_GUARD_SYNTHETIC ')]
            require(len(rows)==1 and json.loads(rows[0].split(b' ',1)[1])=={'accepted':3,'refused':10,'actual_commands':0},'guard_synthetic_shape')
        guard.sample()
    receipt={'status':'hard_preflight_pass','manifest_sha256':manifest,'checks':checks,
             'site31_accepted':9,'site31_refused':34,'identity_accepted':2,'identity_refused':19,'guard_accepted':3,'guard_refused':10,
             'actual_invokes':0,'actual_giant':False,'guard':guard.receipt()}
    put(root/'preflight.json',receipt);emit('PREFLIGHT',receipt)
def initial(source,root):
    require(root.resolve()==root and root.is_dir() and not root.is_symlink(),'owned_root')
    env_setup(root);manifest=materials(source)
    pf=load(root/'preflight.json')
    require(pf['status']=='hard_preflight_pass' and pf['manifest_sha256']==manifest and len(pf['checks'])==5 and pf['site31_accepted']==9 and pf['site31_refused']==34 and pf['identity_accepted']==2 and pf['identity_refused']==19 and pf['guard_accepted']==3 and pf['guard_refused']==10 and pf['actual_invokes']==0 and pf['actual_giant'] is False,'preflight_not_complete')
    guard=strict.Guard(root,source,load(root/'baseline.json'))
    td,tiny=dependencies();m=guard.attach(td.load_preflight(source))
    return manifest,guard,td,tiny,m
def stage(m,source,env,private,name,argv,watch,budget,expected=0,cwd=None):
    mark(name)
    r=m.guarded(argv,cwd if cwd is not None else source,env,private,name,watch,budget=budget,cap=m.CAP)
    rec={'stage':name,'exit':r['exit'],'guard_clear':r['reason'] is None,
         'stdout_sha256':r['logs'].get(name+'.stdout.log'),'stderr_sha256':r['logs'].get(name+'.stderr.log'),
         'watched_bytes_final':r['watched_bytes_final']}
    emit('STEP',rec);require(r['exit']==expected and r['reason'] is None,'guarded_stage')
    return rec
def setup(source,root):
    mark('setup')
    manifest,guard,td,tiny,m=initial(source,root)
    require(not (source/'target').exists(),'fresh_compiler')
    work=root/'setup';work.mkdir();private=work/'private';private.mkdir()
    env=dict(os.environ);env.update(CARGO_NET_OFFLINE='false',CARGO_BUILD_JOBS='1',LC_ALL='C')
    require(Path('/usr/bin/time').is_file(),'gnu_time')
    stages=[]
    def step(name,cmd,budget):
        stages.append(stage(m,source,env,private,name,cmd,work,budget))
    step('apt-index',['sudo','apt-get','update','-qq'],120)
    step('apt-tools',['sudo','apt-get','install','-y','mold','binutils','time'],120)
    step('rust-install',['rustup','toolchain','install','1.100.1','--profile','minimal'],180)
    step('rust-default',['rustup','default','1.100.1'],45)
    step('rust-version',['rustc','-Vv'],30)
    step('mold-version',['mold','--version'],30);step('node-version',['node','--version'],30)
    rust=(private/'rust-version.stdout.log').read_text();mold=(private/'mold-version.stdout.log').read_text();node=(private/'node-version.stdout.log').read_text().strip()
    require('commit-hash: 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf' in rust and 'host: x86_64-unknown-linux-gnu' in rust and 'release: 1.100.1' in rust and 'LLVM version: 23.1.5' in rust and mold.startswith(MOLD) and node=='v22.23.5','toolchain_identity')
    step('cargo-fetch',['cargo','fetch','--locked'],180)
    guard.sample();require(not (source/'target').exists(),'fresh_compiler_after_fetch')
    put(root/'setup.json',{'status':'setup_pass','manifest_sha256':manifest,'steps':stages,'guard':guard.receipt()})
    emit('SETUP',{'status':'setup_pass','steps':len(stages),'guard':guard.receipt()})
def complete(source,root):
    manifest,guard,td,tiny,m=initial(source,root)
    setup_receipt=load(root/'setup.json')
    require(setup_receipt['status']=='setup_pass' and setup_receipt['manifest_sha256']==manifest and len(setup_receipt['steps'])==8 and not (source/'target').exists(),'setup_not_complete')
    # Run unchanged original tiny driver, with only stricter resource caps.
    compiler=source/'target/release/igata';original_work=root/'original-eight';private=root/'private'
    mark('original-eight')
    td.load_preflight=lambda s:m
    argv=sys.argv[:]
    try:
        sys.argv=[str(OBSERVER/'tiny_driver.py'),'--source-root',str(source),'--igata-bin',str(compiler),'--work',str(original_work)]
        with (private/'original.stdout').open('x') as out,(private/'original.stderr').open('x') as err:
            sys.stdout.flush();sys.stderr.flush();saved=(os.dup(1),os.dup(2))
            try:
                os.dup2(out.fileno(),1);os.dup2(err.fileno(),2)
                with contextlib.redirect_stdout(out),contextlib.redirect_stderr(err):code=td.main()
            finally:
                out.flush();err.flush();os.dup2(saved[0],1);os.dup2(saved[1],2);os.close(saved[0]);os.close(saved[1])
    finally:sys.argv=argv
    require(code==0,'original_eight_exit')
    oldpath=original_work/'logs/final-receipt.json';original=load(oldpath)
    observation=original['tiny_execution_observation']
    old_gate=module(OLD_TINY/'gate.py','site31_old_gate')
    require(set(observation['oracle']['passed'])==old_gate.COMMON|{'adapter_rejects_wrong_supported_signatures_and_malformed_calls','generated_guest_calls_only_known_constructor_hooks'},'original_exact_eight_names')
    require(original['status']=='actual_opt_s_tiny_observer_passed' and original['source_revision']==SOURCE and observation['accepted'] is True
            and observation['oracle']['summary']==['ok',8,0,0,0,0] and observation['facts']['child_exit']==observation['facts']['wrapper_exit']==0 and observation['facts']['guard']=='none'
            and compiler.is_file() and not compiler.is_symlink() and digest(compiler)==original['compiler_sha256'],'original_eight_gate')
    guard.sample()
    emit('ORIGINAL',{'status':'original_eight_pass','cases':8,'compiler_sha256':digest(compiler),'private_final_receipt_sha256':digest(oldpath)})
    env=m.actual_env();env['IGATA_BIN']=str(compiler)
    actual_cargo=shutil.which('cargo');wrapper=original_work/'locked-cargo.sh'
    require(actual_cargo and wrapper.is_file() and not wrapper.is_symlink() and digest(wrapper)==original['locked_cargo_wrapper_sha256'],'same_locked_cargo')
    buildenv=m.actual_env('s');buildenv.update(CARGO=str(wrapper),IGATA_GIANT_REAL_CARGO=actual_cargo)
    mark('same-helper')
    same=tiny.run(m,source,root/'same-helper-tiny',compiler,env,buildenv,original,td.profile_gate,td.metadata_graph,MOLD)
    require(same['status']=='actual_same_helper_tiny_parity_pass' and same['original_tiny_exact_cases']==8 and same['staged_positive']==1 and same['intended_mutants']==3,'same_helper_gate')
    emit('SAME_HELPER',{'status':same['status'],'original_cases':8,'positive':1,'intended_mutants':3,'binary_sha256':same['binary_sha256'],'source_sha256':same['source_sha256']})
    guard.sample()
    case=root/'companion';case.mkdir();guest=case/'guest';target=case/'target'
    steps=[]
    def step(name,cmd,watch,budget,runenv=env,expected=0,cwd=None):
        steps.append(stage(m,source,runenv,private,name,cmd,watch,budget,expected,cwd))
    fixture=source/'tests/guests/control.wat'
    step('companion-generate',[str(compiler),'compile',str(fixture),'-o',str(guest),'--split-crates','2'],case,120)
    plain=(MATERIAL/'fixture-plain.rs').read_bytes();helper=(MATERIAL/'site31-helper.rs').read_bytes()
    code=render.render(plain,helper);tests=guest/'tests';tests.mkdir()
    (tests/(TEST+'.rs')).write_bytes(code)
    step('companion-lock',['cargo','generate-lockfile','--offline','--manifest-path',str(guest/'Cargo.toml')],guest,60)
    step('companion-metadata',['cargo','metadata','--locked','--offline','--format-version','1','--manifest-path',str(guest/'Cargo.toml')],guest,60)
    ids=td.metadata_graph(private/'companion-metadata.stdout.log',guest,2);m.group_inventory(guest,count=2);tree=m.tree(guest)
    script=source/'scripts/workloads/duckdb-constructor-check.py'
    step('companion-build',[sys.executable,str(script),'--work',str(case),'--test-name',TEST,'--required-case','site31_bulk_empty','--min-passed','1','--stage','build','--mold-single-thread','--large-code-model'],target,240,buildenv)
    mark('companion-build-identity')
    br=load(case/'diagnostics/build.json');rel=gate.build_receipt(br,m.FLAGS,MOLD)
    profile=td.profile_gate(case/'diagnostics/cargo-build.jsonl',target,ids,TEST)
    from observed_execute import elf_x64
    reported=case/rel;require(reported.is_file() and not reported.is_symlink() and reported.resolve(strict=True)==reported,'reported_binary_path')
    binary=reported.resolve(strict=True);bs=digest(binary)
    gate.binary_identity(br,profile,bs,binary.stat().st_size)
    require(binary.is_relative_to(target.resolve()) and elf_x64(binary) and m.tree(guest)==tree,'companion_binary_identity')
    emit('BUILD_IDENTITY',{'status':'companion_build_identity_pass','binary_sha256':bs,'binary_bytes':binary.stat().st_size,'cargo_build_jsonl_sha256':digest(case/'diagnostics/cargo-build.jsonl'),'historical_build_receipt_sha256':digest(case/'diagnostics/build.json')})
    step('companion-list',[str(binary),'--list'],target,45,buildenv,cwd=guest)
    mark('companion-list-inventory')
    require((private/'companion-list.stderr.log').read_bytes()==b'','inventory_stderr')
    inv=gate.inventory((private/'companion-list.stdout.log').read_bytes(),0)
    rows=[]
    for name,(_,_,_,expected) in gate.CASES.items():
        require(digest(binary)==bs and m.tree(guest)==tree,'before_selected_identity')
        marker=private/(name+'.marker')
        with marker.open('xb'):pass
        step(name,[str(binary),'--exact',name,'--test-threads=1','--nocapture'],target,45,{**buildenv,'IGATA_DUCKDB_SITE31_FILE':str(marker)},expected,cwd=guest)
        mark('companion-marker-identity')
        require(marker.is_file() and not marker.is_symlink() and marker.stat().st_size<=1024,'private_marker_type_bound')
        row=gate.selected(name,expected,(private/(name+'.stdout.log')).read_bytes(),(private/(name+'.stderr.log')).read_bytes(),marker.read_bytes(),bs)
        require(digest(binary)==bs and m.tree(guest)==tree,'after_selected_identity')
        emit('RESULT',row);rows.append(row)
    require([x['case'] for x in rows]==list(gate.CASES) and all(x['binary_sha256']==bs for x in rows),'complete_companion')
    mark('final-identity')
    materials(source)
    guards=[load(root/'preflight.json')['guard'],setup_receipt['guard'],guard.receipt()]
    require(all(x['oom_initial']==x['oom_final']==guards[0]['oom_initial'] for x in guards),'all_phase_oom_identity')
    overall={**guards[-1],**{k:min(x[k] for x in guards) for k in ('minimum_free','minimum_ram')},
             **{k:max(x[k] for x in guards) for k in ('peak_owned','peak_growth')}}
    result={'status':'tiny_result_qualification_pass','production_changed':False,'actual_giant':False,'giant_cause_known':False,
            'original_cases':8,'same_helper_positive':1,'same_helper_intended_mutants':3,
            'companion_cases':3,'ordinary_positive':1,'intended_false_empty_result_controls':2,
            'compiler_sha256':digest(compiler),'companion_binary_sha256':bs,
            'helper_sha256':render.HELPER_SHA,'plain_sha256':render.PLAIN_SHA,'generated_sha256':render.GENERATED_SHA,
            'source_revision':SOURCE,'manifest_sha256':manifest,'guard':overall,'inventory':inv,
            'generated_tree_sha256':gate.sha(json.dumps(tree,sort_keys=True,separators=(',',':')).encode()),
            'same_helper':{'binary_sha256':same['binary_sha256'],'source_sha256':same['source_sha256']},
            'rows':rows,'steps':steps}
    receipt=root/'public/final-receipt.json';put(receipt,result)
    emit('COMPLETE',{k:v for k,v in result.items() if k not in ('rows','steps')}|{'receipt_sha256':digest(receipt)})
def main():
    p=argparse.ArgumentParser();p.add_argument('phase',choices=('preflight','setup','run'))
    p.add_argument('--source',type=Path,required=True);p.add_argument('--root',type=Path,required=True);a=p.parse_args()
    source=a.source.resolve(strict=True);root=a.root.resolve()
    required_root=Path(os.environ['RUNNER_TEMP']).resolve(strict=True)/'igata-site31-tiny-owned-v2'
    workspace=Path(os.environ['GITHUB_WORKSPACE']).resolve(strict=True)
    require(root==required_root and source==workspace/'source' and CONTROL==workspace/'control','exact_owned_scratch_and_checkouts')
    try:
        {'preflight':preflight,'setup':setup,'run':complete}[a.phase](source,root)
        return 0
    except Exception as exc:
        # Never publish exception text, command output, raw marker or path.
        failed={'phase':a.phase,'status':'unaccepted','failure':type(exc).__name__,'stage':CURRENT_STAGE,'actual_giant':False}
        if (root/'public').is_dir() and not (root/'public').is_symlink():
            try:put(root/'public'/('failed-'+a.phase+'.json'),failed)
            except OSError:pass
        emit('FAILED',failed)
        return 1
if __name__=='__main__':raise SystemExit(main())
