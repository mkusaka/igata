#!/usr/bin/env python3
"""One scoped actual giant constructor retry after measured representative opt-s reductions.

Use exactly the previous representative source/toolchain/reference and established
native oracle. The chosen generated guest profile is only opt-level=s. No
normal compiler/runtime/package profile is changed. No automatic fallback.
"""
from __future__ import annotations
import argparse,base64,hashlib,importlib.util,json,math,os,pathlib,re,shutil,subprocess,sys,time
ROOT=pathlib.Path(__file__).resolve().parents[3]
# The reviewed location is fixed in the future control checkout, not the pinned source.
OBSERVER_DIR=ROOT/'docs/verification-evidence/duckdb-execute-observer-wiring'
sys.path.insert(0,str(OBSERVER_DIR))
from observed_execute import final_observation
LOCALIZED_DIR=ROOT/'docs/verification-evidence/duckdb-constructors-opt-s-localized-plan'
sys.path.insert(0,str(LOCALIZED_DIR))
import instrument, localization_gate as localization, tiny_probe
import site31_overlay, site31_return_gate, companion_probe, site31_budget
SOURCE="a8850b26626e5afe6c6f59e39415cdbf00628122fe256cd08068c9a2e955f7f5"
PRELIM_SHA="42afa6a8eca9d9da0b534e2b5f031662a70aa22fd18b893cc00f41837b4e512b"
PRELIM=ROOT/"docs/verification-evidence/duckdb-shard-preflight-corrected-hosted.json"
RUST="20ddd01716a87c0fcf06ae4752d85a4abc15bcdf"
MOLD="mold 2.30.0"
NODE="v22.23.5"
GIANT_BUDGET=120*60
GIANT_CAP=16*1024**3
WHOLE_INTERNAL_BUDGET=149*60
GIANT_EXECUTE_BUDGET=600
REPORT_RESERVE=180
ARCHIVE_SHA512='IewXTNYEjsZCPE9weUWgtjGxUlMRo7qhX0GF6tq/KjK8bnY+RAl4cyUdYUfcdzbyb4b9ZxPC+FOsCcxgaKFWMg=='
PRIOR_WASM_SHA256='45d72a81fba8e57693d890da837c7041310e385e75619a8559839b15388dfe97'
PROFILE="s"
TEST="duckdb-constructors"
CASE="constructors_match_the_official_worker"
SMALL_TEST="duckdb-constructor-host-tests"
SMALL_CASE="generated_guest_calls_only_known_constructor_hooks"

def require(ok,reason):
    if not ok:raise RuntimeError(reason)
def digest(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda:f.read(1024*1024),b''):h.update(block)
    return h.hexdigest()
def put(path,value):
    tmp=path.with_suffix(path.suffix+'.tmp');tmp.write_text(json.dumps(value,indent=2)+'\n');tmp.replace(path)
def prelim(path=PRELIM):
    require(digest(path)==PRELIM_SHA,'representative success receipt identity changed')
    d=json.loads(path.read_text());r=d['compact_report']
    require(d['conclusion']=='success' and d['checkout_sha']==SOURCE and d['workflow_run_id']==53010036580 and d['job_id']==164137279552,'wrong representative run identity')
    require(r['status']=='completed_representative_preflight_only' and r['candidate_margin_not_a_link_proof'] is True and r['selected_groups']==[0,240,23] and PROFILE in r['preliminary_margin_candidates'],'no measured opt-s margin candidate')
    require(set(r['profile_results'])=={'0','1','s'},'incomplete representative profiles')
    require(all(r['profile_results'][p]['compile']['exit']==0 and r['profile_results'][p]['tiny_oracle']['passed']==8 and r['profile_results'][p]['tiny_oracle']['failed']==0 and r['profile_results'][p]['tiny_oracle']['ignored']==0 for p in ('0','1','s')),'representative actual stages incomplete')
    ratios=r['profile_results'][PROFILE]['sample_size_ratios']
    require(set(ratios)=={'igata-group0','igata-group240','igata-group23'} and all(set(x)=={'executable_text','allocated_filebacked'} and all(0<v<=0.75 for v in x.values()) for x in ratios.values()),'opt-s representative margin no longer satisfies gate')
    return {'receipt_sha256':digest(path),'run_id':d['workflow_run_id'],'job_id':d['job_id'],'source_revision':SOURCE,'selected_groups':r['selected_groups'],'opt_s_ratios':ratios,'not_a_giant_link_proof':True}
def load_preflight(source):
    path=source/'scripts/workloads/duckdb-shard-preflight.py'
    require(digest(path)=='d2923b76a5c85cd09c7b6e94fe1a48c49127863fdc5403401c15f69586c3b390','corrected preflight source differs from actual measured runner')
    spec=importlib.util.spec_from_file_location('pinned_shard_preflight',path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
    require(m.MIN_DISK==20*1024**3 and m.MIN_MEM_KIB==4*1024**2 and m.PIN_RUST_COMMIT==RUST,'pinned resource/toolchain profile changed')
    return m

def metadata_graph(path,guest,count):
    data=json.loads(path.read_text());wanted={'igata-guest','igata-support'}|{f'igata-group{i}' for i in range(count)};ids={}
    for pkg in data['packages']:
        name=pkg['name'];manifest=pathlib.Path(pkg['manifest_path'])
        require(name in wanted and name not in ids.values() and pkg['source'] is None and manifest.is_file() and not manifest.is_symlink() and manifest.resolve().is_relative_to(guest.resolve()),'unexpected generated package or nonlocal dependency')
        require(pkg['id'] not in ids and len([t for t in pkg['targets'] if t['kind']==['lib']])==1,'unexpected generated library target or duplicate ID')
        ids[pkg['id']]=name
    require(set(ids.values())==wanted and len(ids)==len(wanted),'actual generated package inventory differs')
    nodes=data.get('resolve',{}).get('nodes',[])
    require({x['id'] for x in nodes}==set(ids) and all(all(dep in ids for dep in n['dependencies']) for n in nodes),'generated dependency graph incomplete or external')
    require(data['resolve']['root'] in ids and ids[data['resolve']['root']]=='igata-guest','wrong generated root')
    require(len(nodes)==len(ids),'duplicate generated dependency node')
    for row in nodes:
        name=ids[row['id']];deps={ids[d] for d in row['dependencies']}
        expected=(wanted-{'igata-guest'}) if name=='igata-guest' else ({'igata-support'} if name.startswith('igata-group') else set())
        require(deps==expected and len(row['dependencies'])==len(deps),'generated dependency graph edge differs')
    return ids

def profile_gate(log,target,ids,test):
    """Require actual fresh profile evidence, all expected rlibs and one exact test executable."""
    found={};chosen=[];finished=[];profile=None
    with log.open() as stream:
        for line in stream:
            if not line.strip():continue
            item=json.loads(line);reason=item.get('reason')
            if reason=='build-finished':finished.append(item.get('success'));continue
            if reason!='compiler-artifact':continue
            package=item['package_id'];require(package in ids,'Cargo artifact outside exact generated dependency graph')
            prof=item['profile'];is_test=prof.get('test')
            require(type(is_test) is bool and str(prof.get('opt_level'))==PROFILE and prof.get('debuginfo') in (0,None) and prof.get('debug_assertions') is True and prof.get('overflow_checks') is True and item.get('fresh') is False,'not fresh, exact dev/test opt-s artifact')
            rest={k:v for k,v in prof.items() if k!='test'}
            if profile is None:profile=rest
            else:require(rest==profile,'unexpected profile variation apart from test bit')
            kind=item['target']['kind'];name=ids[package]
            if kind==['test'] and is_test:
                require(name=='igata-guest' and item['target']['name']==test and isinstance(item.get('executable'),str),'unexpected generated test artifact')
                exe=pathlib.Path(item['executable']);require(exe.is_file() and not exe.is_symlink() and exe.resolve().is_relative_to(target.resolve()),'test executable outside fresh target');chosen.append(exe)
            else:
                require(kind==['lib'] and not is_test and item.get('executable') is None and name not in found,'unexpected/duplicate generated library artifact')
                files=[pathlib.Path(n) for n in item['filenames'] if n.endswith('.rlib')]
                require(len(files)==1 and files[0].is_file() and not files[0].is_symlink() and files[0].resolve().is_relative_to(target.resolve()),'missing or nonlocal actual rlib')
                found[name]={'basename':files[0].name,'bytes':files[0].stat().st_size,'sha256':digest(files[0])}
    require(finished==[True] and len(chosen)==1 and set(found)==set(ids.values()),'incomplete actual fresh opt-s build artifact inventory')
    return {'profile':profile,'libraries':found,'test_binary_sha256':digest(chosen[0]),'test_binary_bytes':chosen[0].stat().st_size,'test_artifacts':1,'build_finished':True}

def exact_test(log,name,count):
    text=log.read_text(errors='strict');summary=re.findall(r'(?m)^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;',text)
    passed=re.findall(r'(?m)^test (\S+) \.\.\. ok\s*$',text)
    require(summary==[(str(count),'0','0','0','0')] and len(passed)==count and len(set(passed))==count and name in passed,'exact unfiltered native constructor oracle result missing')
    return {'passed':count,'failed':0,'ignored':0,'filtered_out':0,'required_case':name,'test_names':passed,'log_sha256':digest(log)}

def compact_failure(path,work,source):
    if not path.is_file():return None
    # Structured bounded diagnostic only; original raw error remains in the artifact.
    raw=path.read_text(errors='replace');matches=re.findall(r'(?m)^.*(?:R_X86_64_[A-Z0-9_]+ out of range|undefined reference|error: linking with|fatal error:|killed by signal).{0,300}$',raw)
    text='\n'.join(matches[-8:])[-2400:].replace(str(work),'<work>').replace(str(source),'<source>')
    return {'raw_log_sha256':digest(path),'isolated_relocation_or_linker_excerpt':text}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('source-root','igata-bin','archive','work','clock-file'):p.add_argument('--'+key,type=pathlib.Path,required=True)
    a=p.parse_args();source=a.source_root.resolve(strict=True);compiler=a.igata_bin.resolve();archive=a.archive.resolve(strict=True);work=a.work.resolve();work.mkdir(parents=True,exist_ok=False);logs=work/'logs';logs.mkdir()
    e={'status':'unverified','scope':'one opt-s-only actual giant DuckDB constructor test-site localization; exact original oracle with single-evaluation diagnostic wrappers; no production/default profile change','stages':{},'profile':PROFILE,'giant_build_budget_s':GIANT_BUDGET,'giant_target_cap_bytes':GIANT_CAP}
    try:
        clock=a.clock_file.resolve(strict=True);temp=pathlib.Path(os.environ['RUNNER_TEMP']).resolve(strict=True)
        require(clock==temp/'duckdb-site31-giant-clock.json' and clock.is_file() and not a.clock_file.is_symlink() and clock.stat().st_size<=256,'clock_file_identity')
        start=json.loads(clock.read_text())
        require(type(start) is dict and set(start)=={'schema','monotonic_start'} and start['schema']==1 and type(start['monotonic_start']) in (int,float) and math.isfinite(start['monotonic_start']),'clock_schema')
        require((WHOLE_INTERNAL_BUDGET,GIANT_BUDGET,GIANT_EXECUTE_BUDGET,REPORT_RESERVE)==(site31_budget.WHOLE_INTERNAL,site31_budget.GIANT_BUILD,site31_budget.GIANT_EXECUTE,site31_budget.REPORT),'exact_budget_module')
        def remaining():return site31_budget.remaining(start['monotonic_start'],time.monotonic())
        require(remaining()>0,'whole_deadline')
        site31_budget.admit(remaining(),'official-build',GIANT_BUDGET)  # impossible after setup: stop before compiler
        with archive.open('rb') as f:archive_sha512=base64.b64encode(hashlib.file_digest(f,'sha512').digest()).decode('ascii')
        require(archive_sha512==ARCHIVE_SHA512,'exact_pinned_archive')
        e['archive_sha512']=archive_sha512
        e['representative']=prelim();require(subprocess.check_output(['git','-C',str(source),'rev-parse','HEAD'],text=True).strip()==SOURCE,'wrong pinned representative compiler checkout')
        require(compiler==source/'target/release/igata' and not (source/'target').exists(),'compiler build target must be fresh under pinned source')
        require(subprocess.check_output(['git','-C',str(source),'status','--porcelain','--untracked-files=no'],text=True)=='','pinned source tracked bytes not clean')
        m=load_preflight(source);rust=subprocess.check_output(['rustc','-Vv'],text=True);mold=subprocess.check_output(['mold','--version'],text=True).strip();node=subprocess.check_output(['node','--version'],text=True).strip()
        require(RUST in rust and 'host: x86_64-unknown-linux-gnu' in rust and 'release: 1.100.1' in rust and 'LLVM version: 23.1.5' in rust and mold.startswith(MOLD) and node==NODE,'representative native toolchain pin differs')
        e['toolchain']={'rustc':rust,'mold':mold,'node':node,'cargo':subprocess.check_output(['cargo','--version'],text=True).strip()};e['archive_sha256']=digest(archive);e['source_revision']=SOURCE
        e['repo_input_hashes']={n:digest(source/n) for n in ('Cargo.toml','Cargo.lock','scripts/duckdb-wasm-abi.sh','scripts/workloads/duckdb-constructor-check.py','scripts/workloads/duckdb-constructor-host.wat','scripts/workloads/duckdb-constructors.rs','scripts/workloads/duckdb-constructor-host-tests.rs','scripts/workloads/duckdb-init-host.rs','scripts/workloads/duckdb-loader-host.rs','scripts/workloads/duckdb-table-fixture.rs','scripts/workloads/duckdb-reference.cjs','scripts/workloads/duckdb-link-fixture.cjs')}
        system_oom=tiny_probe.global_oom()
        env=m.actual_env();env['IGATA_BIN']=str(compiler);actual_cargo=shutil.which('cargo');require(actual_cargo is not None,'missing pinned cargo');wrapper=work/'locked-cargo.sh';wrapper.write_text('#!/bin/sh\nset -eu\n[ "$1" = test ] || exit 64\nexec "$IGATA_GIANT_REAL_CARGO" "$@" --locked\n');wrapper.chmod(0o700)
        buildenv=m.actual_env(PROFILE);buildenv.update(CARGO=str(wrapper),IGATA_GIANT_REAL_CARGO=actual_cargo)
        e['locked_cargo_wrapper_sha256']=digest(wrapper)
        def stage(name,cmd,watch,budget,cap,runenv=None):
            reservation=site31_budget.admit(remaining(),name,budget)
            if name=='official-build':
                e['official_build_budget_gate']=reservation
                print('IGATA_DUCKDB_GIANT_SITE31_BUDGET '+json.dumps(e['official_build_budget_gate'],separators=(',',':')),flush=True)
                put(logs/'progress.json',e)
            require(tiny_probe.global_oom()==system_oom,'system OOM counter changed before child')
            result=m.guarded(cmd,source,runenv if runenv is not None else env,logs,name,watch,budget=budget,cap=cap);e['stages'][name]=result;put(logs/'progress.json',e);m.accepted(result,name);require(tiny_probe.global_oom()==system_oom,'system OOM counter changed after child');return result
        # Fetch of the exact repository lock was performed by the setup step;
        # compile the pinned compiler offline with the unchanged release profile.
        stage('compiler-build',['cargo','build','--locked','--offline','--release','-j1','--bin','igata'],source/'target',600,m.CAP)
        require(compiler.is_file() and not compiler.is_symlink() and os.access(compiler,os.X_OK),'fresh pinned compiler executable absent')
        e['compiler_sha256']=digest(compiler);put(logs/'progress.json',e)
        def lock_and_graph(label,case,count):
            guest=case/'guest';stage(label+'-lock',['cargo','generate-lockfile','--offline','--manifest-path',str(guest/'Cargo.toml')],guest,60,m.CAP)
            stage(label+'-metadata',['cargo','metadata','--locked','--offline','--format-version','1','--manifest-path',str(guest/'Cargo.toml')],guest,60,m.CAP)
            ids=metadata_graph(logs/(label+'-metadata.stdout.log'),guest,count);inventory=m.group_inventory(guest,count=count)
            if label=='official':
                require(m.select(inventory)==e['representative']['selected_groups'],'real generated representative group selection differs')
                e['representative_groups_recomputed']=m.select(inventory)
            files=m.tree(guest);put(logs/(label+'-generated-file-sha256.json'),files);return ids,files
        def actual(label,case,ids,files,test,name,count,budget,cap):
            target=case/'target';require(not target.exists(),'refuse existing generated target')
            diag=case/'diagnostics';script=source/'scripts/workloads/duckdb-constructor-check.py'
            common=[sys.executable,str(script),'--work',str(case),'--test-name',test,'--required-case',name,'--min-passed',str(count)]
            stage(label+'-build',[*common,'--stage','build','--mold-single-thread','--large-code-model'],target,budget,cap,buildenv)
            br=json.loads((diag/'build.json').read_text());require(br['exit']==0 and br['mold_comment_observed'] is True and br['link']['code_model']=='large' and br['link']['rustflags']==m.FLAGS and br['link']['mold_version'].startswith(MOLD),'actual linker identity differs')
            profile=profile_gate(diag/'cargo-build.jsonl',target,ids,test);require(profile['test_binary_sha256']==br['test_binary_sha256'],'actual test binary provenance differs')
            put(logs/(label+'-actual-cargo-profile.json'),profile);require(m.tree(case/'guest')==files,'generated source/lock changed during actual build')
            # Build/profile/source/tree identity is admitted BEFORE attempting child launch.
            preprofile=logs/(label+'-actual-cargo-profile.json');events=logs/(label+'-execute-events')
            e[label+'_preexecute']={'test_binary_sha256':profile['test_binary_sha256'],'test_binary_bytes':profile['test_binary_bytes'],'actual_library_count':len(profile['libraries']),'actual_cargo_profile_receipt_sha256':digest(preprofile),'generated_manifest_sha256':digest(logs/(label+'-generated-file-sha256.json'))}
            put(logs/'progress.json',e)
            result=None;oracle_verified=False;marker=None;return_marker=None
            exec_env=buildenv
            if label=='official':
                marker=diag/'private-stage-marker.jsonl'
                with marker.open('xb'):pass
                return_marker=diag/'private-site31-return-marker.jsonl'
                with return_marker.open('xb'):pass
                exec_env={**buildenv,'IGATA_DUCKDB_STAGE_FILE':str(marker),'IGATA_DUCKDB_SITE31_FILE':str(return_marker)}
            try:
                cmd=[sys.executable,str(OBSERVER_DIR/'observed_execute.py'),'--source-script',str(script),'--work',str(case),'--profile-receipt',str(preprofile),'--profile',label,'--events',str(events)]
                site31_budget.execute_admit(remaining())
                require(tiny_probe.global_oom()==system_oom,'system OOM before actual execute')
                result=m.guarded(cmd,source,exec_env,logs,label+'-execute',target,budget=GIANT_EXECUTE_BUDGET,cap=cap)
                e['stages'][label+'-execute']=result;put(logs/'progress.json',e);m.accepted(result,label+'-execute')
                er=json.loads((diag/'execute.json').read_text());require(er['exit']==0 and er['required_case_passed'] is True and er['test_binary_sha256']==profile['test_binary_sha256'],'actual exact binary execution identity differs')
                oracle=exact_test(diag/'test.log',name,count);require(m.tree(case/'guest')==files,'generated source/lock changed during execution')
                oracle_verified=True
            finally:
                observation=final_observation(label,events,diag/'test.log',result,oracle_verified)
                e[label+'_execution_observation']=observation
                put(logs/(label+'-execution-observation.json'),observation)
                # Emit bounded named structured diagnostic even on wrapper failure.
                print('IGATA_DUCKDB_EXECUTE_OBSERVATION '+json.dumps(observation,separators=(',',':')),flush=True)
                put(logs/'progress.json',e)
                if label=='official':
                    try:
                        require(marker is not None and marker.is_file() and not marker.is_symlink() and marker.stat().st_size<=8192,'private marker bound')
                        loc=localization.official(marker.read_bytes(),observation,e['expected_site_counts'])
                    except (ValueError,RuntimeError,OSError,UnicodeError,TypeError,KeyError):
                        loc={'status':'official_marker_invalid_or_missing','original_oracle_accepted':observation.get('accepted') is True,'marker_sha256':digest(marker) if marker is not None and marker.is_file() and not marker.is_symlink() and marker.stat().st_size<=8192 else None}
                    e['official_localization']=loc
                    d=loc.get('diagnostic',{});compact_localization={'status':loc['status'],'original_oracle_accepted':loc['original_oracle_accepted'],'marker_status':d.get('marker_status'),'marker_sha256':d.get('marker_sha256',loc.get('marker_sha256')),'last_phase':d.get('last_phase'),'site_counts':d.get('site_counts'),'failure':d.get('failure')}
                    print('IGATA_DUCKDB_GIANT_DIAG_OFFICIAL '+json.dumps(compact_localization,separators=(',',':')),flush=True)
                    ret=site31_return_gate.observe(return_marker,loc,observation,e['official_preexecute'])
                    e['official_result_return']=ret
                    print('IGATA_DUCKDB_GIANT_SITE31_RETURN '+json.dumps(ret,separators=(',',':')),flush=True)
                    put(logs/'progress.json',e)
            require(observation['accepted'],'exact execution observation unaccepted')
            require(tiny_probe.global_oom()==system_oom,'system OOM after actual execute')
            if label=='official':
                require(e['official_localization']['status']=='original_oracle_pass_and_complete_markers','instrumented marker parity unaccepted')
                require(e['official_result_return']['status']=='site31_returned_ok_empty' and e['official_result_return']['boundary_return_observed'] is True,'site31_success_marker_parity')
            e[label]={'actual_library_count':len(profile['libraries']),'profile':profile['profile'],'test_binary_sha256':profile['test_binary_sha256'],'test_binary_bytes':profile['test_binary_bytes'],'oracle':oracle,'generated_manifest_sha256':digest(logs/(label+'-generated-file-sha256.json')),'actual_cargo_profile_receipt_sha256':digest(logs/(label+'-actual-cargo-profile.json'))};put(logs/'progress.json',e)
        # Fresh tiny actual oracle under only opt=s, same native large-model flags.
        tiny=work/'tiny';tiny.mkdir();stage('tiny-generate',[str(compiler),'compile',str(source/'scripts/workloads/duckdb-constructor-host.wat'),'-o',str(tiny/'guest'),'--split-crates','2'],tiny,120,m.CAP)
        tests=tiny/'guest/tests';tests.mkdir()
        for n in (SMALL_TEST+'.rs','duckdb-init-host.rs','duckdb-loader-host.rs','duckdb-table-fixture.rs'):shutil.copyfile(source/'scripts/workloads'/n,tests/n)
        ids,files=lock_and_graph('tiny',tiny,2);actual('tiny',tiny,ids,files,SMALL_TEST,SMALL_CASE,8,240,m.CAP)
        e['same_helper_tiny']=tiny_probe.run(m,source,work/'marker-tiny',compiler,env,buildenv,e,profile_gate,metadata_graph,MOLD)
        require(e['same_helper_tiny']['status']=='actual_same_helper_tiny_parity_pass','same helper tiny hard gate')
        print('IGATA_DUCKDB_GIANT_DIAG_TINY_COMPLETE '+json.dumps({k:e['same_helper_tiny'][k] for k in ('status','original_tiny_exact_cases','staged_positive','intended_mutants','binary_sha256','source_sha256')},separators=(',',':')),flush=True)
        put(logs/'progress.json',e)
        require(remaining()>REPORT_RESERVE,'remaining_tiny_budget_refused')
        e['site31_companion_tiny']=companion_probe.run(m,source,work/'site31-companion',compiler,env,buildenv,e,metadata_graph,profile_gate,MOLD,system_oom,remaining)
        require(e['site31_companion_tiny']['status']=='actual_site31_same_helper_tiny_pass','site31_companion_hard_gate')
        print('IGATA_DUCKDB_GIANT_SITE31_TINY_COMPLETE '+json.dumps({k:e['site31_companion_tiny'][k] for k in ('status','actual_cases','ordinary_positive','intended_false_empty_result_controls','compiler_sha256','binary_sha256','helper_sha256','generated_sha256')},separators=(',',':')),flush=True)
        put(logs/'progress.json',e)
        site31_budget.admit(remaining(),'official-build',GIANT_BUDGET)  # impossible after tiny: stop before official generation
        official=work/'official';stage('official-generate',['bash',str(source/'scripts/duckdb-wasm-abi.sh'),'--prepare-constructors',str(official),str(archive)],official,300,m.CAP)
        e['official_wasm_sha256']=digest(official/'duckdb-mvp.wasm');require(e['official_wasm_sha256']==PRIOR_WASM_SHA256,'same_pinned_official_wasm');guest=official/'guest';e['official_fixture_hashes']={n:digest(guest/'tests'/n) for n in ('loader.tsv','linked.tsv','before-ctors-bindings.tsv','after-ctors-bindings.tsv','guest-slots.tsv','ctor-host-calls.tsv','before-ctors.bin','after-ctors.bin','duckdb-constructors.rs')}
        test=guest/'tests/duckdb-constructors.rs'
        require(not test.is_symlink() and test.read_bytes()==(source/'scripts/workloads/duckdb-constructors.rs').read_bytes(),'original prepared official oracle bytes')
        instrumented,sites,overlay_identity=site31_overlay.render(test.read_bytes())
        require(instrument.sha(instrumented)==site31_overlay.NEW and sites=={str(k):v for k,v in localization.SITES.items()},'exact stage and return diagnostic transformation')
        e['expected_site_counts']=localization.expected_giant_counts(guest/'tests')
        e['official_instrumentation']={'original_test_sha256':digest(test),'instrumented_test_sha256':instrument.sha(instrumented),'site_lines':sites,'erasure_exact':True,**overlay_identity}
        test.write_bytes(instrumented)
        ids,files=lock_and_graph('official',official,256);actual('official',official,ids,files,TEST,CASE,7,GIANT_BUDGET,GIANT_CAP)
        require(all(digest(source/n)==h for n,h in e['repo_input_hashes'].items()) and subprocess.check_output(['git','-C',str(source),'status','--porcelain','--untracked-files=no'],text=True)=='','pinned compiler/oracle source identity changed')
        e['status']='actual_opt_s_giant_constructors_passed'
    except Exception as exc:
        e['status']='unaccepted';e['failure_category']=type(exc).__name__
        fixed={'clock_file_identity','clock_schema','clock_monotonic','exact_budget_module','budget_shape','unchanged_giant_build_cap','remaining_budget_refused','remaining_execute_budget_refused','remaining_tiny_budget_refused','remaining_companion_budget_refused','whole_deadline','exact_pinned_archive','same_pinned_official_wasm','site31_companion_hard_gate','site31_success_marker_parity'}
        e['failure_code']=exc.args[0] if type(exc) in (ValueError,RuntimeError) and len(exc.args)==1 and type(exc.args[0]) is str and exc.args[0] in fixed else None
    finally:
        receipt=logs/'final-receipt.json';put(receipt,e)
        public=work/'public';public.mkdir()
        safe={'status':e['status'],'scope':'one test-only official constructor localization, no production change','source_revision':e.get('source_revision'),'profile':PROFILE,'giant_build_budget_s':GIANT_BUDGET,'giant_target_cap_bytes':GIANT_CAP,'private_full_receipt_sha256':digest(receipt),'candidate_adopted':False}
        for key in ('compiler_sha256','archive_sha256','official_wasm_sha256','official_fixture_hashes','official_instrumentation','expected_site_counts','repo_input_hashes','representative','tiny_preexecute','official_preexecute','tiny_execution_observation','official_execution_observation','same_helper_tiny','official_localization','archive_sha512','site31_companion_tiny','official_result_return','official_build_budget_gate'):
            if key in e:safe[key]=e[key]
        safe['stages']={n:{k:r[k] for k in ('status','exit','elapsed_s','max_child_rss_kib','disk_free_before','disk_free_after','watched_bytes_final') if k in r} for n,r in e['stages'].items()}
        safe['failure_code']=e.get('failure_code')
        kind=e.get('failure_category');safe['failure_category']=kind if kind in ('ValueError','RuntimeError','AssertionError','OSError','FileNotFoundError','JSONDecodeError') else 'other' if kind else None
        # Structural source/fixture names, known metadata, numerical stage
        # records, content digests; no raw log or raw binary.
        data=json.dumps(safe,sort_keys=True,indent=2)+'\n'
        require(len(data.encode())<=256*1024,'public structured receipt bound')
        require(not re.search(r'(?i)(?:file://|(?<![A-Za-z0-9_./])/[A-Za-z_.~-][^\\s]*|[A-Z]:[\\\\/])',data),'unexpected absolute path in public receipt')
        (public/'receipt.json').write_text(data)
        compact={'status':safe['status'],'source_revision':safe['source_revision'],'compiler_sha256':safe.get('compiler_sha256'),'official_wasm_sha256':safe.get('official_wasm_sha256'),'original_tiny_accepted':safe.get('tiny_execution_observation',{}).get('accepted'),'same_helper_tiny_status':safe.get('same_helper_tiny',{}).get('status'),'official_oracle_accepted':safe.get('official_execution_observation',{}).get('accepted'),'official_localization_status':safe.get('official_localization',{}).get('status'),'site31_companion_status':safe.get('site31_companion_tiny',{}).get('status'),'site31_return_status':safe.get('official_result_return',{}).get('status'),'focused_failure_discriminant_observed':safe.get('official_result_return',{}).get('focused_failure_discriminant_observed',False),'failure_category':safe['failure_category'],'failure_code':safe['failure_code'],'receipt_sha256':digest(public/'receipt.json')}
        print('IGATA_DUCKDB_GIANT_DIAG_COMPLETE '+json.dumps(compact,separators=(',',':')),flush=True)
    return int(e['status']!='actual_opt_s_giant_constructors_passed')
if __name__=='__main__':raise SystemExit(main())
