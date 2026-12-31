"""Run the actual G/R parent orchestration + reporters on mocked child outputs.

No network, compiler, solver, guest/runtime benchmark or Git command is executed.
Exact source/installation/download/build boundaries are deliberately mocked here;
the real stored material manifest, independent gate functions, run.main, reporting,
failure wrapper, final reporter and summary consistency checks are not mocked.
"""
import argparse,ast,contextlib,importlib.util,io,json,os,runpy,subprocess,sys,tempfile
from pathlib import Path
from unittest.mock import patch
import run as driver
from guard import put,sha
from gr_gate import NAMES,SCOPES,SEEDS
ROOT=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('synthetic_gr',ROOT/'synthetic-gr.py')
mock_data=importlib.util.module_from_spec(spec);spec.loader.exec_module(mock_data)
pins=json.loads((ROOT/'source-pins.json').read_text())
plan=json.loads((ROOT/'i32-helper-normal-performance-source-pins.json').read_text())
COMPLETE=['structural-preflight','ordinary-positive','generation-20270108','generation-20270109','guest-runtime-build','filtered-ordinary-build']
A_DATA=b'nonexecutable synthetic reference binary identity'
B_DATA=b'nonexecutable synthetic candidate binary identity'
ID={'A':mock_data.h(A_DATA),'B':mock_data.h(B_DATA)}
mock_data.ID=ID
MOCK_COMMIT='9'*64
MAX_SCRATCH=3*1024*1024
def read(p):return json.loads(p.read_text())
def forbidden(*args,**kwargs):raise AssertionError('synthetic must not execute any external process')
def physical_bytes(p):return sum(f.stat().st_blocks*512 for f in p.rglob('*') if f.is_file() and not f.is_symlink())

def scenario(input_dir,mode):
    outputs=io.StringIO();captured={}
    with tempfile.TemporaryDirectory(prefix='mock-parent-',dir=os.environ.get('TMPDIR','/tmp')) as td:
        r=Path(td);base=r/'mock-base';base.mkdir();scratch=r/'scratch';out=r/'out';candidate=scratch/'candidate-source'
        for n,f in pins['fixtures'].items():
            inp=input_dir/(n+'.wasm');assert inp.stat().st_size==f['bytes'] and sha(inp)==f['sha256']
        source_hashes={str(base/'Cargo.lock'):driver.LOCK_SHA}
        source_hashes.update({str(candidate/n):h for n,h in pins['source_hashes'].items()})
        source_hashes.update({str(candidate/n):h for n,h in plan['harness_sha256_unchanged_by_ghost_delta'].items()})
        source_hashes.update({str(base/n):h for n,h in plan['harness_sha256_unchanged_by_ghost_delta'].items() if n.startswith('scripts/') or n=='tests/fixtures/mix.wat'})
        def fake_sha(p):
            p=Path(p)
            if str(p) in source_hashes:return source_hashes[str(p)]
            return sha(p)
        def fake_git(src,*args):
            src=Path(src);assert src in (base,candidate)
            if args==('status','--porcelain'):return ''
            if args==('rev-parse','HEAD'):return pins['remote_baseline'] if src==base or not (candidate/'mock-commit').exists() else MOCK_COMMIT
            if args==('rev-parse','HEAD^{tree}'):return pins['baseline_tree'] if src==base else pins['candidate_tree']
            if args==('rev-parse','HEAD^'):return pins['remote_baseline']
            if args==('write-tree',):return pins['candidate_tree']
            if args==('diff','--cached','--check'):return ''
            if args==('diff','--name-only',pins['remote_baseline'],MOCK_COMMIT):return '\n'.join(pins['normal_delta'])
            raise AssertionError('unexpected simulated git operation')
        def fake_command(args,**kw):
            assert len(args)==3 and args[1]=='-c' and 'importlib.metadata.version' in args[2]
            return '51.0.0'
        def fake_acquire(runner,name,url,path,digest):
            n=name.removeprefix('fetch-');assert n in pins['fixtures']
            f=pins['fixtures'][n]
            assert digest==f['sha256'] and url=='https://raw.githubusercontent.com/'+f['path']
            path.symlink_to(input_dir/(n+'.wasm'));assert sha(path)==digest
        def reserve(path,data):
            # Keep mocked records compact and check each child write before allocation.
            old=path.stat().st_blocks*512 if path.exists() else 0
            growth=((len(data)+4095)//4096)*4096
            assert physical_bytes(ROOT)-old+growth<=MAX_SCRATCH
            return data
        def compact_put(path,value):
            data=reserve(path,(json.dumps(value,sort_keys=True,separators=(',',':'))+'\n').encode())
            with path.open('xb') as f:f.write(data)
        def compact_jl(path,rows):
            data=reserve(path,''.join(json.dumps(x,sort_keys=True,separators=(',',':'))+'\n' for x in rows).encode())
            with path.open('xb') as f:f.write(data)
        def mutate(path,fn):
            value=read(path);fn(value);path.write_bytes(reserve(path,json.dumps(value,sort_keys=True,separators=(',',':')).encode()))
        class MockRunner:
            def __init__(self,s,o,paths):
                assert s==scratch and o==out
                self.start={'fs_free':1<<40,'fs_used':0,'mem_available':1<<40,'cgroup_headroom':None}
                self.steps=[];self.max_scratch=0
            def observe(self):
                actual=physical_bytes(ROOT);self.max_scratch=max(self.max_scratch,actual);assert actual<=MAX_SCRATCH
                captured['scratch_max_bytes']=self.max_scratch
                return self.start.copy()
            def allowed(self,observation):return observation==self.start
            def run(self,name,args,**kw):
                self.steps.append({'name':name,'exit':0,'guard':None,'raw_log_sha256':mock_data.h(b'')})
                if name=='candidate-worktree':candidate.mkdir()
                elif name=='candidate-local-commit':(candidate/'mock-commit').touch()
                elif name in ('candidate-patch-check','candidate-patch-apply','cargo-fetch','runtime-venv','runtime-wheel'):pass
                elif name=='structural-preflight':
                    d=out/'structural';d.mkdir()
                    rows=[{'workload':n,'scope':s,'wasm_bytes':mock_data.PIN[n,s]['input_wasm_bytes'],'A_rust_bytes':100,
                           'B_rust_bytes':95,'B_minus_A_bytes':-5,'expanded_calls':3,'exact_structural_normalization':True}
                           for n in NAMES for s in SCOPES]
                    mock_data.jl(d/'pairs.jsonl',rows)
                    put(d/'summary.json',{'pair_count':10,'full_scope_count':5,'all_equivalent':True,
                          'reference_sha256':ID['A'],'candidate_sha256':ID['B'],'raw_pair_sha256':sha(d/'pairs.jsonl'),'pairs':rows})
                elif name=='ordinary-positive':
                    (scratch/'ordinary-scratch').mkdir();mock_data.ordinary(out/'ordinary')
                    if mode=='ordinary-tamper':mutate(out/'ordinary/ordinary-receipt.json',lambda x:x.update(new_width_mutant_executed=True))
                elif name.startswith('generation-'):
                    seed=int(name.split('-')[-1]);d=out/str(seed);mock_data.gen(d,seed)
                    # The original synthetic writer precomputes its own gate; only mocked child
                    # output is emitted to the real parent, which performs the actual gate here.
                    (d/'strict-gate.json').unlink()
                    if mode=='generation-tamper' and seed==SEEDS[0]:
                        f=d/'rows.jsonl';f.write_text('\n'.join(f.read_text().splitlines()[:-1])+'\n')
                elif name=='guest-runtime-build':
                    if mode=='child-failure':
                        self.steps[-1].update(exit=143,guard={'simulated_guard':True})
                        raise RuntimeError('not-for-public-output /private/synthetic/path')
                    mock_data.runtime(out/'runtime')
                elif name=='filtered-ordinary-build':
                    mock_data.filtered(out/'filtered')
                    if mode=='filtered-tamper':mutate(out/'filtered/completion.json',lambda x:x['rows'][0]['A'].update(tests=[0,0,0]))
                else:raise AssertionError('unexpected simulated child')
                self.observe()
            def build(self,name,src,target,expected_commit,expected_tree,env,flags):
                assert name in ('reference','candidate') and src in (base,candidate)
                assert not target.exists();target.mkdir()
                binary=target/'igata';arm='A' if name=='reference' else 'B';binary.write_bytes(A_DATA if arm=='A' else B_DATA)
                assert sha(binary)==ID[arm]
                record={'binary_sha256':ID[arm],'binary_bytes':binary.stat().st_size,'target_disk_bytes':binary.stat().st_size,
                        'raw_build_log_sha256':mock_data.h(),'actual_root_compiled':True,'fresh_target':True,'exit':0}
                receipt=out/(name+'-build.json');put(receipt,record)
                self.steps.append({'name':name,'exit':0,'guard':None,'raw_log_sha256':record['raw_build_log_sha256']})
                self.observe();return binary,receipt,record
        args=['run.py','--baseline-source',str(base),'--materials',str(ROOT),'--scratch',str(scratch),'--out',str(out)]
        with contextlib.ExitStack() as stack:
            for name,value in {'Runner':MockRunner,'sha':fake_sha,'git':fake_git,'command':fake_command,'acquire':fake_acquire,
                               'tools':lambda *a:({'SYNTHETIC':'1'}, {})}.items():
                stack.enter_context(patch.object(driver,name,value))
            for name in ('Popen','run','check_output'):
                stack.enter_context(patch.object(subprocess,name,forbidden))
            stack.enter_context(patch.object(sys,'argv',args))
            stack.enter_context(patch.object(mock_data,'put',compact_put))
            stack.enter_context(patch.object(mock_data,'jl',compact_jl))
            actual_binding=driver.check_filtered
            if mode=='missing-import':del driver.check_filtered
            failed=False
            try:
                with contextlib.redirect_stdout(outputs):
                    try:driver.main()
                    except AssertionError:failed=True
            finally:
                if mode=='missing-import':driver.check_filtered=actual_binding
            lines=outputs.getvalue().splitlines()
            stage_lines=[x for x in lines if x.startswith('IGATA_I32_GR_STAGE_')]
            stage_payloads=[json.loads(x.split(' ',1)[1]) for x in stage_lines]
            assert all(x['verified_stage_only'] and x['whole_scope_complete'] is False and x['candidate_adopted'] is False for x in stage_payloads)
            assert all(len(x.encode())<=4096 and '/private/' not in x and str(r) not in x for x in lines)
            if mode=='complete':
                if failed or len(stage_lines)!=78:
                    print(json.dumps({'synthetic_unexpected_failure':failed,'stage_line_count':len(stage_lines),
                        'failure_lines':[x for x in lines if x.startswith('IGATA_I32_GR_FAILURE ')],
                        'scratch_max_bytes':captured.get('scratch_max_bytes')},sort_keys=True),file=sys.stderr)
                assert not failed and len(stage_lines)==78
                assert sum(x.startswith('IGATA_I32_GR_STAGE_GENERATION ') for x in lines)==20
                assert sum(x.startswith('IGATA_I32_GR_STAGE_FILTERED_METRIC ') for x in lines)==5
                assert sum(x.startswith('IGATA_I32_GR_STAGE_BUILD_DETAIL ') for x in lines)==12
                assert read(out/'GR-completion.json')['completed']==COMPLETE
                assert not any(x.startswith('IGATA_I32_GR_FAILURE ') for x in lines)
                reporter=io.StringIO()
                with patch.object(sys,'argv',['success-report.py',str(out),str(ROOT)]),contextlib.redirect_stdout(reporter):
                    runpy.run_path(str(ROOT/'success-report.py'),run_name='__main__')
                final=reporter.getvalue().splitlines()
                assert len(final)==57 and final[-1].startswith('IGATA_I32_GR_COMPLETE ')
                assert all(len(x.encode())<=4096 for x in final)
                captured['final_lines']=len(final)
            else:
                assert failed and not (out/'GR-completion.json').exists()
                errors=[x for x in lines if x.startswith('IGATA_I32_GR_FAILURE ')];assert len(errors)==1
                err=json.loads(errors[0].split(' ',1)[1]);assert err==read(out/'first-failure.json')
                if mode in ('missing-import','filtered-tamper'):
                    assert len(stage_lines)==72 and err['stage']=='filtered-ordinary-build' and err['completed']==COMPLETE[:-1]
                    assert err['last_process']['exit']==0 and not err['guard']
                    assert err['error_class']==('NameError' if mode=='missing-import' else 'AssertionError')
                    assert err['location']['basename']==('run.py' if mode=='missing-import' else 'gr_gate.py')
                    if mode=='missing-import':
                        target=next(x for x in ast.walk(ast.parse((ROOT/'run.py').read_text())) if isinstance(x,ast.Call) and isinstance(x.func,ast.Name) and x.func.id=='check_filtered')
                        assert err['location']['line']==target.lineno
                elif mode=='generation-tamper':
                    assert len(stage_lines)==3 and err['stage']=='generation-20270108' and err['completed']==COMPLETE[:2] and err['error_class']=='AssertionError'
                    assert err['last_process']['exit']==0 and not err['guard']
                elif mode=='ordinary-tamper':
                    assert len(stage_lines)==2 and err['stage']=='ordinary-positive' and err['completed']==COMPLETE[:1] and err['error_class']=='AssertionError'
                elif mode=='child-failure':
                    assert len(stage_lines)==23 and err['stage']=='guest-runtime-build' and err['completed']==COMPLETE[:4] and err['error_class']=='RuntimeError'
                    assert err['last_process']['exit']==143 and err['guard']
                else:raise AssertionError('unexpected mode')
                assert all(x['stage']!=err['stage'] for x in stage_payloads)
                captured['failure']={k:err[k] for k in ('stage','error_class','location','completed','guard')}
            captured.update(mode=mode,verified_stage_lines=len(stage_lines),stdout_sha256=mock_data.h(outputs.getvalue().encode()))
        assert physical_bytes(ROOT)<=MAX_SCRATCH
        captured['physical_bytes_end']=physical_bytes(ROOT)
        return captured

def original_controls(source):
    # Rerun the original 15 independent control fixtures and exact Node validator.
    # Only their mock data serialization is compacted, not any validator or control.
    for n in ('scripts/workloads/check-generation.cjs','scripts/perf.sh','tests/fixtures/mix.wat'):
        assert sha(source/n)==plan['harness_sha256_unchanged_by_ghost_delta'][n]
    def reserve(path,data):
        old=path.stat().st_blocks*512 if path.exists() else 0
        assert physical_bytes(ROOT)-old+((len(data)+4095)//4096)*4096<=MAX_SCRATCH
        return data
    def compact_put(path,value):
        data=reserve(path,(json.dumps(value,sort_keys=True,separators=(',',':'))+'\n').encode())
        with path.open('xb') as f:f.write(data)
    def compact_jl(path,rows):
        data=reserve(path,''.join(json.dumps(x,sort_keys=True,separators=(',',':'))+'\n' for x in rows).encode())
        # Original synthetic jl intentionally overwrites its own tamper fixture;
        # preserve that control's replacement semantics with compact serialization.
        path.write_bytes(data)
    actual_run=subprocess.run;actual_check=subprocess.check_output
    def allowed_args(args):
        node=len(args)==5 and args[0]=='node' and args[1]=='-e' and Path(args[3])==source/'scripts/workloads/check-generation.cjs'
        reporter=len(args)==5 and args[:2]==[sys.executable,'-B'] and Path(args[2])==ROOT/'success-report.py' and Path(args[4])==ROOT
        assert node or reporter, 'only exact pure validators permitted'
    def limited_run(args,**kw):allowed_args(args);return actual_run(args,**kw)
    def limited_check(args,**kw):allowed_args(args);return actual_check(args,**kw)
    captured=io.StringIO()
    with patch.object(mock_data,'put',compact_put),patch.object(mock_data,'jl',compact_jl),patch.object(subprocess,'run',limited_run),patch.object(subprocess,'check_output',limited_check),patch.object(sys,'argv',['synthetic-gr.py',str(source)]),contextlib.redirect_stdout(captured):
        mock_data.main()
    result=json.loads(captured.getvalue())
    assert result['rejected_controls']==15 and result['actual_standard_JSON_validator_sets_on_synthetic_rows']==64 and result['compact_report_lines']==57
    assert physical_bytes(ROOT)<=MAX_SCRATCH
    return result

def observer_controls():
    import stage_report
    assert not stage_report.safe_value({'workload':'/private/not-allowlisted'})
    assert not stage_report.safe_value({'measurement':float('nan')})
    assert not stage_report.safe_value({'private/path':1})
    try:raise NameError('/private/not-allowlisted')
    except NameError as exc:
        assert stage_report.failure_fields(exc,ROOT)=={'error_class':'NameError','location':None}
    return 4

def main():
    assert Path(os.environ.get('TMPDIR','')).resolve()==ROOT
    p=argparse.ArgumentParser();p.add_argument('--pinned-local-inputs',required=True,type=Path);p.add_argument('--pinned-source',required=True,type=Path);a=p.parse_args()
    results=[scenario(a.pinned_local_inputs.resolve(),mode) for mode in
             ('complete','missing-import','ordinary-tamper','generation-tamper','filtered-tamper','child-failure')]
    controls=original_controls(a.pinned_source.resolve());observer=observer_controls()
    print(json.dumps({'status':'synthetic_actual_parent_orchestration_only_PASS','scenarios':results,'original_controls':controls,
                      'observer_rejection_controls':observer,'actual_compiler_runtime_or_ci_executed':False,
                      'real_parent_gates_and_final_reporter':True,'pins_and_external_process_boundaries_mocked':True,
                      'source_and_artifacts_not_actual_measurements':True,'total_scratch_cap_bytes':MAX_SCRATCH},sort_keys=True))
if __name__=='__main__':main()
