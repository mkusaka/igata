"""Mock only external identity/process/resource boundaries; execute actual driver and report postprocessing."""
import ast, contextlib, copy, hashlib, importlib.util, io, json, pathlib, sys, tempfile, traceback
from types import SimpleNamespace
from unittest.mock import patch
P=pathlib.Path(__file__).parent
M='docs/performance-data/b35701a0/reservation-hosted-plan'
FIX=P/'source'/M/'driver.py'
OLD=P/'driver.py'
def load(file,name):
    spec=importlib.util.spec_from_file_location(name,file); mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod);return mod
def put(p,v):p.write_text(json.dumps(v,sort_keys=True)+'\n')
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def event_rows(d,scope,policy,smaps,mutation):
    schedule={'requested_jobs':0,'body_count':755,'encoded_body_bytes':496713,'jobs':4 if mutation!='schedule' or policy!='reserve' else 5}
    empty={k:0 for k in d.APPEND}
    calls,header,code=(690,10000,20000) if scope=='full-module' else (3,100,200)
    if mutation=='pair_used' and policy=='reserve':code+=1
    used=header+code+calls*d.DISPATCH_BYTES
    capacity=used if policy=='reserve' else used+600
    append={'calls':calls,'header_len':header,'header_capacity':header+8,'code_len':code,'code_capacity':code+50,'final_len':used,'final_capacity':capacity,'max_final_slack':capacity-used}
    phases=[]
    for phase in d.FIXED:
        if phase=='after_lower_all':
            phases.extend((('before_lower_batch',0,{'remaining':755}),('after_lower_batch',0,{'result_count':755,'retained_code_len':120,'retained_code_capacity':190}),('after_emit_batch',0,{'remaining':0})))
        extra={'schedule':schedule,'before_lower_all':{'body_count':755},'after_lower_all':{'batch_count':1}}.get(phase,{})
        phases.append((phase,None,extra))
    events=[]
    for i,(phase,batch,extra) in enumerate(phases):
        e={'phase':phase,'batch':batch,'extra':extra,'policy':policy,'elapsed_ns':(i+1)*12345,
           'vm_rss_kib':900+i,'vm_hwm_kib':1100-i if i==2 else 1100+i,'rss_anon_kib':500,'rss_file_kib':400,'threads':1,
           'append':dict(append if i>=phases.index(('after_lower_all',None,{'batch_count':1})) else empty)}
        if smaps and phase in ('after_input_read','before_lower_all','after_lower_all','after_commit'):
            e['mapping_rss_observation']={'available':True,'self_executable_mapping_count':2,'self_executable_mapping_rss_kib':300,'other_inode_mapping_rss_kib':200,'inode_zero_mapping_rss_kib':100,'total_mapping_rss_kib':601 if mutation=='mapping_sum' else 600,'sample_elapsed_ns':45}
        events.append(e)
    return events
def actual_main(d,root,mode,mutation=None):
    src=root/'src';src.mkdir(exist_ok=True);(src/'scripts/workloads').mkdir(parents=True,exist_ok=True)
    (src/'scripts/workloads/generation-time.c').write_text('synthetic boundary only')
    base=root/'base';base.write_bytes(b'reference synthetic')
    probe=root/'probe';probe.write_bytes(b'probe synthetic')
    lua=root/'lua';lua.write_bytes(b'x'*520025)
    norm='a'*64;pr='b'*64
    ident={'baseline_commit':d.BASE,'baseline_tree':d.BASE_TREE,'normal_commit':norm,'normal_tree':d.NORMAL_TREE,'probe_commit':pr,'probe_tree':d.PROBE_TREE,'reference_sha256':digest(base),'probe_sha256':digest(probe),'same_runner_reference_and_probe_builds':True,'lock_sha256':d.LOCK_SHA}
    ir=root/'identity.json';put(ir,ident)
    ar=root/'reference-build.json';br=root/'probe-build.json'
    flags={'synthetic':True}
    put(ar,{'commit':d.BASE,'tree':d.BASE_TREE,'binary_sha256':digest(base),'actual_root_compiled':True,'exit':0,'flags':flags,'source_lock_sha256':d.LOCK_SHA})
    put(br,{'commit':pr,'tree':d.PROBE_TREE,'binary_sha256':digest(probe),'actual_root_compiled':True,'exit':0,'flags':flags,'source_lock_sha256':d.LOCK_SHA})
    tmp=root/'tmp';tmp.mkdir(exist_ok=True)
    out=root/('mapping-only' if mode else 'phase')
    def fake_git(s,*a):
        if a==('rev-parse',norm+'^{tree}'):return d.NORMAL_TREE
        if a==('rev-parse',norm+'^'):return d.BASE
        if a==('rev-parse',pr+'^'):return norm
        if a==('rev-parse','HEAD'):return pr
        if a==('rev-parse','HEAD^{tree}'):return d.PROBE_TREE
        if a==('status','--porcelain'):return ''
        if a==('rev-parse',d.BASE+'^{tree}'):return d.BASE_TREE
        if a==('diff','--name-only',d.BASE,norm):return 'src/lower.rs'
        if a==('diff','--name-only',norm,pr):return 'src/lib.rs\nsrc/lower.rs\nsrc/reservation_probe.rs'
        raise AssertionError(('unexpected git boundary',a))
    def fake_run(args,**kw):
        args=list(map(str,args))
        if args[0]=='git':assert args[3:5]==['diff','--quiet'];return SimpleNamespace(returncode=0)
        if args[0]=='cc':pathlib.Path(args[-1]).write_bytes(b'synthetic timer marker');return SimpleNamespace(returncode=0)
        r=pathlib.Path(args[args.index('-o')+1]);r.mkdir()
        scope='entry-filtered' if '--entry' in args else 'full-module'
        if args[0]==str(base):
            (r/'guest.rs').write_text(scope);return SimpleNamespace(returncode=0)
        assert pathlib.Path(args[0]).name=='generation-time' and args[1]==str(probe)
        env=kw['env'];pol=env['IGATA_RESERVATION_PROBE'];assert bool(env.get('IGATA_RESERVATION_SMAPS'))==mode
        (r/'guest.rs').write_text('modified' if mutation=='tree' and pol=='reserve' else scope)
        events=event_rows(d,scope,pol,mode,mutation)
        return SimpleNamespace(returncode=0,stderr=('\n'.join('IGATA_RESERVATION '+json.dumps(e) for e in events)+'\n').encode(),stdout=b'999999 2000\n')
    argv=[str(d.__file__),'--source',str(src),'--baseline',str(base),'--probe',str(probe),'--baseline-receipt',str(ar),'--probe-receipt',str(br),'--identity',str(ir),'--lua',str(lua),'--out',str(out),'--tmp',str(tmp)]+(['--smaps'] if mode else [])
    # Identity check, subprocesses and resource-capacity boundary are synthetic;
    # all event, pairing, output tree digest, raw files and completion gates are real.
    with patch.object(d,'git',fake_git),patch.object(d.subprocess,'run',fake_run),patch.object(d,'sha',lambda f:d.PIN if f==lua else digest(f)),patch.object(d,'free',lambda f:None),patch.object(sys,'argv',argv):
        with contextlib.redirect_stdout(io.StringIO()):d.main()
    return out
def assert_reject(d,mutation,mode,typ,marker):
    with tempfile.TemporaryDirectory(dir=P,prefix='negative-') as tmp:
        try:actual_main(d,pathlib.Path(tmp),mode,mutation)
        except typ as e:
            detail=d.compact_failure_record(e)
            assert marker in detail,(marker,detail)
            return {'type':type(e).__name__,'check':json.loads(detail)['check']}
        raise AssertionError(('mutation accepted',mutation))
def wrap_and_report(d,root):
    # Run the exact existing wrapper postprocess AST nodes with already-created
    # synthetic external receipts, not a way to simulate a passing actual job.
    w=load(P/'run.py','wrapper');r=load(P/'success-report.py','reporter')
    module=ast.parse((P/'run.py').read_text())
    main=next(n for n in module.body if isinstance(n,ast.FunctionDef) and n.name=='main')
    tr=next(n for n in main.body if isinstance(n,ast.Try))
    idx=next(i for i,n in enumerate(tr.body) if ast.unparse(n)=='assert statuses == [True, True]')
    post=ast.Module(body=tr.body[idx:],type_ignores=[])
    def wrapper_exec(node,nspace):
        exec(compile(node,str(P/'run.py'),'exec'),nspace)
    ns=dict(w.__dict__,statuses=[True,True],out=root,ir=root/'identity.json')
    wrapper_exec(post,ns)
    steps=[dict(name=n,exit=0,guard=None,target_final_stable_bytes=1234,target_disk_bytes_max=1234) for n in ('reference','probe','phase','mapping-only')]
    runner=SimpleNamespace(start={'synthetic':True},observe=lambda:{'synthetic':True},steps=steps)
    idx=next(i for i,n in enumerate(main.body) if isinstance(n,ast.Expr) and "resource-summary.json" in ast.unparse(n))
    ns.update(runner=runner,failure=None)
    wrapper_exec(ast.Module(body=main.body[idx:],type_ignores=[]),ns)
    summary=r.make_summary(root)
    assert summary['counts'][:6]==[32,16,2,4,2,2]
    s=r.PREFIX+json.dumps(summary,sort_keys=True,separators=(',',':'),allow_nan=False)
    assert len(s.encode())<=4096
    # Tampered raw evidence must fail before printing any success summary.
    path=root/'phase/runs.jsonl';raw=path.read_bytes()
    path.write_bytes(raw+b'\n')
    try:r.make_summary(root)
    except AssertionError:pass
    else:raise AssertionError('manifest tamper accepted')
    path.write_bytes(raw)
    # Also test semantic gate despite a rehashed manifest.
    path=root/'mapping-only/completion.json';raw=path.read_bytes();c=json.loads(raw);c['all_tree_matches']=False;put(path,c)
    manifest_path=root/'artifact-manifest.json';manifest_raw=manifest_path.read_bytes();m=json.loads(manifest_raw)
    m['files']['mapping-only/completion.json']=digest(path);m['bytes_before_manifest']=sum(f.stat().st_size for f in root.rglob('*') if f.is_file() and f.name!='artifact-manifest.json');put(manifest_path,m)
    try:r.make_summary(root)
    except AssertionError:pass
    else:raise AssertionError('rehashed semantic tamper accepted')
    path.write_bytes(raw);manifest_path.write_bytes(manifest_raw)
    return {'counts':summary['counts'],'summary_bytes':len(s.encode()),'raw_manifest_tamper_rejected':True,'rehashed_completion_tamper_rejected':True}
old=load(OLD,'old_driver');new=load(FIX,'new_driver')
# Reproduce old terminal shadow defect in BOTH actual driver paths.
old_controls=[assert_reject(old,None,mode,AttributeError,'separate_smaps_observation') for mode in (False,True)]
with tempfile.TemporaryDirectory(dir=P,prefix='positive-') as tmp:
    root=pathlib.Path(tmp);actual_main(new,root,False);actual_main(new,root,True)
    for name,n,pairs,mode in [('phase',32,16,False),('mapping-only',4,2,True)]:
        out=root/name;c=json.loads((out/'completion.json').read_text());assert (c['runs'],c['pairs'],c['separate_smaps_observation'])==(n,pairs,mode)
        assert c['all_tree_matches'] and c['all_append_used_bytes_matches'] and not c['official_performance'] and c['sample_exclusions']==0
        assert sum(len(json.loads(s)['sampled_hwm_decreases']) for s in (out/'runs.jsonl').read_text().splitlines())==n
    # Put only wrapper artifact files into separate artifact dir, not mock executables/input.
    art=root/'artifact';art.mkdir()
    for name in ('phase','mapping-only','identity.json','reference-build.json','probe-build.json'):
        (root/name).rename(art/name)
    complete=wrap_and_report(new,art)
negative={}
for mutation,mode,typ,marker in [('pair_used',False,AssertionError,"['append'][k]"),('schedule',False,AssertionError,'expected_schedule'),('tree',False,RuntimeError,'output tree diverged'),('mapping_sum',True,AssertionError,"total_mapping_rss_kib")]:
    negative[mutation]=assert_reject(new,mutation,mode,typ,marker)
receipt={'synthetic_only_no_compiler_execution':True,'mocked_external_boundaries':['git/source identity','fixture sha','subprocess compile/generation/timer','free capacity'],'actual_production_driver_event_pair_tree_postprocess':True,'actual_unchanged_wrapper_completion_and_manifest_ast':True,'actual_unchanged_success_reporter':True,'old_shadow_controls':old_controls,'fixed':complete,'negative_controls':negative,'no_adoption':True}
put(P/'synthetic-receipt.json',receipt)
print(json.dumps(receipt,sort_keys=True))
