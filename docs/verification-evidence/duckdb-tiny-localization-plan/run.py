#!/usr/bin/env python3
"""One extra tiny test-only staged fixture after the unchanged original tiny gate."""
import argparse,hashlib,importlib.util,json,os,shutil,subprocess,sys
from pathlib import Path
import gate,instrument
ROOT=Path(__file__).resolve().parents[3]
OLD=ROOT/'docs/verification-evidence/duckdb-execute-observer-wiring'
SOURCE='a8850b26626e5afe6c6f59e39415cdbf00628122fe256cd08068c9a2e955f7f5'
TEST='duckdb-staged-fixture'
def require(ok,reason):
    if not ok:raise ValueError(reason)
def digest(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def put(path,obj):
    with path.open('x') as f:json.dump(obj,f,indent=2,sort_keys=True);f.write('\n')
def load(path):return json.loads(path.read_text())
def compact(prefix,obj):
    s=prefix+json.dumps(obj,separators=(',',':'),sort_keys=True);require(len(s.encode())<=4096,'compact bound');print(s,flush=True)
def module(path,label):
    spec=importlib.util.spec_from_file_location(label,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def global_oom():
    vals=[int(l.split()[1]) for l in Path('/proc/vmstat').read_text().splitlines() if l.startswith('oom_kill ')]
    require(len(vals)==1 and vals[0]>=0,'system OOM counter')
    return vals[0]
def main():
    p=argparse.ArgumentParser()
    for n in ('source','original-work','stage-work','out'):p.add_argument('--'+n,type=Path,required=True)
    q=p.parse_args();source=q.source.resolve();old=q.original_work.resolve();work=q.stage_work.resolve();out=q.out.resolve()
    require(not work.exists(),'fresh isolated staged fixture work');work.mkdir();out.mkdir(exist_ok=True)
    private=work/'private';private.mkdir();stage='source-identity';state={'status':'unaccepted','results':[],'production_changed':False,'official_giant_cause_known':False}
    try:
        material=Path(__file__).resolve().parent;manifest=load(material/'materials-sha256.json')
        require(set(manifest)=={'fixture.wat','fixture-plain.rs','instrument.py','gate.py','source-pins.json','run.py','test_materials.py','README.md','workflow.yml','synthetic-receipt.json'} and all(digest(material/n)==h for n,h in manifest.items()),'material SHA gate')
        pins=load(material/'source-pins.json')
        require(subprocess.check_output(['git','-C',source,'rev-parse','HEAD'],text=True).strip()==SOURCE and not subprocess.check_output(['git','-C',source,'status','--porcelain','--untracked-files=no'],text=True).strip(),'pinned immutable compiler source')
        require(all(digest(source/n)==h for n,h in pins['source_files'].items()),'exact original source pins')
        generation_path=ROOT/'docs/verification-evidence/duckdb-tiny-generation-six-actual-success.json'
        require(digest(generation_path)==pins['generation_six_success_receipt_sha256'],'prior exact generation receipt bytes')
        generation=load(generation_path)
        require(generation['run']==pins['generation_six_success_run'] and generation['status']=='actual_generation_only_exact_six_complete' and generation['actual']['completion']['valid']==5 and generation['actual']['completion']['intended_validation_rejection']==1 and generation['native_test_executed'] is False,'prior independent generation gate')
        require(digest(OLD/'materials.sha256')==pins['original_tiny_material_manifest_sha256'] and digest(OLD/'tiny_driver.py')==pins['original_tiny_driver_sha256'],'unchanged original tiny source')
        original=load(old/'logs/final-receipt.json');tiny=original['tiny_execution_observation']
        require(original['status']=='actual_opt_s_tiny_observer_passed' and original['source_revision']==SOURCE and tiny['accepted'] is True and tiny['oracle']['summary']==['ok',8,0,0,0,0] and tiny['facts']['child_exit']==tiny['facts']['wrapper_exit']==0 and tiny['facts']['guard']=='none','actual unchanged original eight gate')
        require(set(tiny['oracle']['passed'])==gate.COMMON|{'adapter_rejects_wrong_supported_signatures_and_malformed_calls','generated_guest_calls_only_known_constructor_hooks'},'original exact named eight')
        compiler=source/'target/release/igata';require(compiler.is_file() and not compiler.is_symlink() and digest(compiler)==original['compiler_sha256'],'same fresh actual compiler')
        state['original_tiny']={'observation':tiny,'original_final_receipt_sha256':digest(old/'logs/final-receipt.json'),'compiler_sha256':digest(compiler)}
        compact('IGATA_DUCKDB_TINY_LOCALIZATION_ORIGINAL ',state['original_tiny'])
        td=module(OLD/'tiny_driver.py','tiny_driver');m=td.load_preflight(source)
        from observed_execute import elf_x64
        start_oom=global_oom();start_events=m.memory()['events']
        def resource():
            m0=m.memory();require(shutil.disk_usage(work).free>=m.MIN_DISK and m0['host_kib']['MemAvailable']>=m.MIN_MEM_KIB and global_oom()==start_oom and all(m0['events'][k]==start_events[k] for k in ('oom','oom_kill')),'global disk RAM OOM gate')
        env=m.actual_env();env['IGATA_BIN']=str(compiler)
        wrapper=old/'locked-cargo.sh';require(wrapper.is_file() and digest(wrapper)==original['locked_cargo_wrapper_sha256'],'old locked wrapper')
        cargo=shutil.which('cargo');require(cargo is not None,'pinned cargo')
        buildenv=m.actual_env('s');buildenv.update(CARGO=str(wrapper),IGATA_GIANT_REAL_CARGO=cargo)
        def step(name,cmd,cwd,watch,budget,runenv,expected=0):
            nonlocal stage
            stage=name;resource()
            ret=m.guarded(cmd,cwd,runenv,private,name,watch,budget=budget,cap=m.CAP)
            observed={'name':name,'expected_exit':expected,'exit':ret['exit'],'guard_clear':ret['reason'] is None,'watched_bytes_final':ret['watched_bytes_final'],'stdout_sha256':ret['logs'].get(name+'.stdout.log'),'stderr_sha256':ret['logs'].get(name+'.stderr.log')}
            put(out/(name+'-step.json'),observed);compact('IGATA_DUCKDB_TINY_LOCALIZATION_STEP ',observed)
            require(ret['reason'] is None and ret['exit']==expected,'exact child status/resource gate')
            resource();return (private/(name+'.stdout.log')).read_bytes(),(private/(name+'.stderr.log')).read_bytes()
        case=work/'case';case.mkdir();guest=case/'guest';target=case/'target'
        current=(material/'fixture.wat').read_bytes();needle=b'(func $integer (param i32 i32 i32 i32 i32))'
        require(digest(material/'fixture.wat')==pins['fixture_wat_sha256'] and current.count(needle)==1 and gate.sha(current.replace(needle,b'(func $integer (param i32 i32 i32 i32))'))==pins['prior_invalid_combined_fixture_wat_sha256'],'exact sole arity correction')
        state['prior_generation_gate']={'receipt_sha256':pins['generation_six_success_receipt_sha256'],'run':pins['generation_six_success_run'],'actual_compiler_sha256':generation['actual']['compiler']['compiler_sha256'],'fresh_compiler_identical':digest(compiler)==generation['actual']['compiler']['compiler_sha256'],'native_test_executed':False}
        step('generate',[str(compiler),'compile',str(material/'fixture.wat'),'-o',str(guest),'--split-crates','2'],source,case,120,env)
        tests=guest/'tests';tests.mkdir()
        for n in ('duckdb-init-host.rs','duckdb-loader-host.rs','duckdb-table-fixture.rs'):
            shutil.copyfile(source/'scripts/workloads'/n,tests/n)
        generated,sites=instrument.render((material/'fixture-plain.rs').read_bytes(),pins['plain_test_sha256'])
        require(instrument.sha(generated)==pins['instrumented_test_sha256'] and sites==pins['sites'],'exact test source and mapping')
        (tests/(TEST+'.rs')).write_bytes(generated)
        wrappers=[line for f in sorted((guest/'src').rglob('*.rs')) for line in f.read_text().splitlines() if 'pub fn export_slot_target(' in line]
        require(len(wrappers)==1 and 'self.execute(5,&[])' in wrappers[0],'exact generated function index binding')
        state['target_binding']={'export':'slot_target','wasm_function_index':5,'generated_wrapper_sha256':gate.sha(wrappers[0].encode()),'instrumented_test_sha256':instrument.sha(generated),'plain_test_sha256':pins['plain_test_sha256']}
        step('lock',['cargo','generate-lockfile','--offline','--manifest-path',str(guest/'Cargo.toml')],source,guest,60,env)
        step('metadata',['cargo','metadata','--locked','--offline','--format-version','1','--manifest-path',str(guest/'Cargo.toml')],source,guest,60,env)
        ids=td.metadata_graph(private/'metadata.stdout.log',guest,2);m.group_inventory(guest,count=2)
        tree=m.tree(guest);require('tests/'+TEST+'.rs' in tree,'test tree identity')
        put(out/'generated-tree.json',tree);state['generated_tree_sha256']=digest(out/'generated-tree.json')
        script=source/'scripts/workloads/duckdb-constructor-check.py'
        step('build',[sys.executable,str(script),'--work',str(case),'--test-name',TEST,'--required-case','staged_positive','--min-passed','1','--stage','build','--mold-single-thread','--large-code-model'],source,target,240,buildenv)
        br=load(case/'diagnostics/build.json')
        require(br['exit']==0 and br['mold_comment_observed'] is True and br['link']['code_model']=='large' and br['link']['rustflags']==m.FLAGS and br['link']['mold_version'].startswith(td.MOLD),'actual pinned linker identity')
        profile=td.profile_gate(case/'diagnostics/cargo-build.jsonl',target,ids,TEST)
        binary=(case/br['test_executable']).resolve(strict=True);bs=digest(binary)
        require(binary.is_relative_to(target.resolve()) and not binary.is_symlink() and elf_x64(binary) and bs==br['test_binary_sha256']==profile['test_binary_sha256'] and binary.stat().st_size==profile['test_binary_bytes'] and len(profile['libraries'])==4,'fresh test binary identity')
        require(m.tree(guest)==tree,'generated tree changed')
        state['binary']={'sha256':bs,'bytes':profile['test_binary_bytes'],'profile':profile['profile'],'local_libraries':len(profile['libraries']),'format':'ELF64 x86_64','build_profile_sha256':gate.sha(json.dumps(profile,sort_keys=True).encode())}
        st,er=step('list',[str(binary),'--list'],guest,target,45,buildenv)
        require(not er,'unexpected inventory stderr');inventory=gate.inventory(st,0);state['inventory']=inventory
        for name,bad in gate.CASES.items():
            expected=101 if bad else 0
            require(digest(binary)==bs,'binary changed before case')
            stdout,stderr=step(name,[str(binary),'--exact',name,'--test-threads=1','--nocapture'],guest,target,45,buildenv,expected)
            stage=name+'-strict-oracle';row=gate.selected(name,expected,stdout,stderr,sites,bs)
            require(digest(binary)==bs and m.tree(guest)==tree,'binary or tree changed during case')
            state['results'].append(row);put(out/(name+'.json'),row);compact('IGATA_DUCKDB_TINY_LOCALIZATION_CASE ',row)
        final=gate.aggregate(tiny,inventory,state['results'],bs);resource()
        require(digest(compiler)==original['compiler_sha256'] and all(digest(source/n)==h for n,h in pins['source_files'].items()),'final source/compiler identity')
        state.update(final)
    except Exception as exc:
        state['failure']={'stage':stage,'class':type(exc).__name__ if type(exc).__name__ in ('ValueError','AssertionError','RuntimeError','OSError','FileNotFoundError','JSONDecodeError') else 'other'}
        compact('IGATA_DUCKDB_TINY_LOCALIZATION_FAILURE ',state['failure'])
    put(out/'completion.json',state)
    if state['status']!='actual_tiny_localization_gate_complete':return 1
    compact('IGATA_DUCKDB_TINY_LOCALIZATION_COMPLETE ',{'status':state['status'],'original_tiny_exact_cases':8,'staged_positive':1,'intended_mutants':3,'completion_sha256':digest(out/'completion.json'),'official_giant_cause_known':False})
    return 0
if __name__=='__main__':raise SystemExit(main())
