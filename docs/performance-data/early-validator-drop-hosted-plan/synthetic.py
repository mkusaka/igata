"""Full synthetic external-boundary preflight. No actual compiler, build, benchmark or network."""
import ast,contextlib,hashlib,io,json,os,pathlib,subprocess,sys,tempfile,traceback
from types import SimpleNamespace
from unittest.mock import patch
T=pathlib.Path(__file__).parent;M=T/'materials'
sys.path.insert(0,str(M))
import driver as d
import run as w
import witness as v
import importlib.util
spec=importlib.util.spec_from_file_location('report',M/'success-report.py');report=importlib.util.module_from_spec(spec);spec.loader.exec_module(report)
pins=json.loads((M/'source-pins.json').read_text())
RUN=subprocess.run;CHECK=subprocess.check_output
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def put(p,x):p.write_text(json.dumps(x,sort_keys=True)+'\n')
def fresh_root(root):
    art=root/'artifact';art.mkdir()
    source=root/'src';source.mkdir();(source/'Cargo.lock').write_text('synthetic lock boundary')
    scripts=source/'scripts/workloads';scripts.mkdir(parents=True);(scripts/'generation-time.c').write_text('synthetic timer boundary');(scripts/'check-generation.cjs').write_bytes((T/'check-generation.cjs').read_bytes())
    inputs=root/'inputs';inputs.mkdir()
    for n in d.NAMES:(inputs/(n+'.wasm')).write_text('synthetic fixture boundary')
    tmp=root/'tmp';tmp.mkdir()
    A=root/'base';B=root/'candidate';N=root/'negative'
    for p in (A,B,N):p.write_text(str(p.name)+' synthetic binary boundary')
    fixture=root/'fixture.wat';fixture.write_bytes(b'mocked external process fixture')
    identity={'baseline_commit':d.BASE,'baseline_tree':d.BASE_TREE,'candidate_commit':'a'*64,'candidate_tree':d.CANDIDATE_TREE,'negative_commit':'b'*64,'negative_tree':pins['negative_tree'],'baseline_sha256':sha(A),'candidate_sha256':sha(B),'negative_sha256':sha(N),'lock_sha256':d.LOCK_SHA,'fixture_sha256':sha(fixture),'input_pins_sha256':sha(M/'input-pins.jsonl'),'same_runner':True}
    flags={'synthetic_external_boundary':True};builds=[]
    for name,which,exe in [('reference','baseline',A),('candidate','candidate',B),('negative','negative',N)]:
        p=art/(name+'-build.json');put(p,{'commit':identity[which+'_commit'],'tree':identity[which+'_tree'],'binary_sha256':sha(exe),'actual_root_compiled':True,'fresh_target':True,'exit':0,'source_lock_sha256':d.LOCK_SHA,'flags':flags});builds.append(p)
    return SimpleNamespace(art=art,source=source,inputs=inputs,tmp=tmp,A=A,B=B,N=N,fixture=fixture,identity=identity,builds=builds)
def synthetic_seed(x,seed,mode):
    def fake_check(args,**kw):
        args=list(map(str,args))
        if args[0]=='node':return CHECK(args,**kw)
        assert args[0]=='git'
        q=args[3:]
        if q==['status','--porcelain']:return ''
        if q==['rev-parse',d.BASE]:return d.BASE
        if q==['rev-parse',d.BASE+'^{tree}']:return d.BASE_TREE
        if q==['rev-parse','HEAD']:return x.identity['candidate_commit']
        if q==['rev-parse','HEAD^{tree}']:return d.CANDIDATE_TREE
        if q==['rev-parse','HEAD^']:return d.BASE
        if q==['diff','--name-only',d.BASE,x.identity['candidate_commit']]:return '\n'.join(pins['normal_source_delta'])
        raise AssertionError(('unexpected git check',q))
    def fake_run(args,**kw):
        args=list(map(str,args))
        if args[0]=='node':return RUN(args,**kw)
        if args[0]=='git':assert args[3:5]==['diff','--quiet'];return SimpleNamespace(returncode=0)
        if args[0]=='cc':pathlib.Path(args[-1]).write_text('timer boundary');return SimpleNamespace(returncode=0)
        timed=pathlib.Path(args[0]).name=='generation-time'
        binary=pathlib.Path(args[1 if timed else 0])
        assert binary in (x.A,x.B)
        project=pathlib.Path(args[args.index('-o')+1]);project.mkdir()
        n=pathlib.Path(args[3 if timed else 2]).stem;assert n in d.NAMES
        scope='filtered' if '--entry' in args else 'full'
        shape=n+':'+scope+'\n'
        if mode=='tree' and binary==x.B and not timed:shape=shape.replace(':',';')
        (project/'guest.rs').write_text(shape)
        elapsed=(60_000_000 if mode=='fail-gates' and binary==x.B else 40_000_000)
        peak=(11000 if mode=='fail-gates' and binary==x.B else 9000)
        return SimpleNamespace(returncode=0,stdout=f'{elapsed} {peak}\n'.encode(),stderr=b'')
    argv=[str(d.__file__),'--seed',str(seed),'--source',str(x.source),'--baseline-rev',d.BASE,'--baseline-build-receipt',str(x.builds[0]),'--candidate-build-receipt',str(x.builds[1]),'--baseline',str(x.A),'--candidate',str(x.B),'--inputs',str(x.inputs),'--receipt',str(M/'input-pins.jsonl'),'--out',str(x.art/str(seed)),'--tmp',str(x.tmp)]
    with patch.object(d,'check_inputs',lambda *_:None),patch.object(d,'sha',lambda p:d.LOCK_SHA if p==x.source/'Cargo.lock' else sha(p)),patch.object(d,'free',lambda _:10*1024**3),patch.object(d.subprocess,'check_output',fake_check),patch.object(d.subprocess,'run',fake_run),patch.object(sys,'argv',argv),contextlib.redirect_stdout(io.StringIO()):
        d.main()
def fake_witness(x,mode,mutation=None):
    binary=x.A if mode=='positive' else x.N
    out=x.art/(('baseline' if mode=='positive' else 'negative')+'-witness.json')
    def fake(args,**kw):
        name=args[-1];assert pathlib.Path(args[0])==binary
        if mutation=='compile-error':return SimpleNamespace(returncode=1,stdout=b'',stderr=b'build failed')
        if name=='nullable_default':
            val=(b'[1]\n' if mode=='positive' or mutation=='correct' else b'[0]\n')
            return SimpleNamespace(returncode=0,stdout=val,stderr=b'')
        if name=='scalar_default':return SimpleNamespace(returncode=0,stdout=b'[0]\n',stderr=b'')
        return SimpleNamespace(returncode=1,stdout=b'',stderr=b'UninitializedElement' if name=='nullable_trap' else b'Unreachable')
    argv=[str(v.__file__),'--mode',mode,'--binary',str(binary),'--fixture',str(x.fixture),'--out',str(out)]
    with patch.object(v.subprocess,'run',fake),patch.object(sys,'argv',argv),contextlib.redirect_stdout(io.StringIO()):v.main()
def package(x):
    fake_witness(x,'positive');fake_witness(x,'negative')
    tests=[{'stage':name,'passed':count,'failed':0,'ignored':0,'raw_log_sha256':hashlib.sha256(name.encode()).hexdigest()} for name,_,count in w.TEST_STAGES]
    put(x.art/'focused-tests.json',tests);put(x.art/'identity.json',x.identity)
    w.complete(x.art,x.identity,tests)
    names=['reference','candidate','negative','seed-20270112','seed-20270113','baseline-witness','negative-witness']
    steps=[{'name':name,'exit':0,'guard':None,'target_final_stable_bytes':2048,'target_disk_bytes_max':2048} for name in names]
    steps.extend({'name':'test-'+test['stage'],'exit':0,'guard':None,'raw_log_sha256':test['raw_log_sha256']} for test in tests)
    # Execute exact wrapper final evidence packaging AST with synthetic resource receipts.
    main=next(n for n in ast.parse((M/'run.py').read_text()).body if isinstance(n,ast.FunctionDef) and n.name=='main')
    idx=next(i for i,n in enumerate(main.body) if isinstance(n,ast.Expr) and 'resource-summary.json' in ast.unparse(n))
    ns=dict(w.__dict__,runner=SimpleNamespace(start={'synthetic':True},observe=lambda:{'synthetic':True},steps=steps),out=x.art,failure=None)
    exec(compile(ast.Module(body=main.body[idx:],type_ignores=[]),str(M/'run.py'),'exec'),ns)
def compact_success(x,gate):
    result=report.make_summary(x.art,M);assert result['both_candidate_gates_pass'] is gate
    buf=io.StringIO()
    with patch.object(sys,'argv',[str(report.__file__),str(x.art),str(M)]),contextlib.redirect_stdout(buf):report.main()
    lines=buf.getvalue().splitlines();assert len(lines)==3 and all(len(s.encode())<=4096 for s in lines)
    return [len(s.encode()) for s in lines]
def tamper_reject(x,rehash):
    path=x.art/'20270112/rows.jsonl';original=path.read_bytes();manifest=x.art/'artifact-manifest.json';prior=manifest.read_bytes()
    lines=path.read_text().splitlines();r=json.loads(lines[0]);r['block_index']=999;lines[0]=json.dumps(r,sort_keys=True);path.write_text('\n'.join(lines)+'\n')
    if rehash:
        m=json.loads(prior);m['files']['20270112/rows.jsonl']=sha(path);m['bytes_before_manifest']=sum(f.stat().st_size for f in x.art.rglob('*') if f.is_file() and f.name!='artifact-manifest.json');put(manifest,m)
    try:report.make_summary(x.art,M)
    except AssertionError:pass
    else:raise AssertionError('tampered evidence accepted')
    path.write_bytes(original);manifest.write_bytes(prior)
def size(root):return sum(f.stat().st_size for f in root.rglob('*') if f.is_file())
results={}
for mode,gate in [('pass-gates',True),('fail-gates',False)]:
    with tempfile.TemporaryDirectory(dir=T,prefix='complete-synthetic-') as temp:
        root=pathlib.Path(temp);x=fresh_root(root)
        for seed in d.SEEDS:synthetic_seed(x,seed,mode)
        package(x);lengths=compact_success(x,gate);n=size(root)
        assert n<=2*1024**2
        tamper_reject(x,False);tamper_reject(x,True)
        results[mode]={'timed_rows':640,'pairs':320,'tree_checks':80,'strict_node_checks':64,'candidate_gate':gate,'compact_line_bytes':lengths,'artifact_and_synthetic_scratch_bytes':n,'manifest_and_rehashed_semantic_tamper_rejected':True}
for mutation in ('correct','compile-error'):
    with tempfile.TemporaryDirectory(dir=T,prefix='witness-negative-') as temp:
        x=fresh_root(pathlib.Path(temp))
        try:fake_witness(x,'negative',mutation)
        except AssertionError:results['wrong_witness_'+mutation+'_rejected']=True
        else:raise AssertionError('mutant false pass')
with tempfile.TemporaryDirectory(dir=T,prefix='tree-negative-') as temp:
    x=fresh_root(pathlib.Path(temp))
    try:synthetic_seed(x,d.SEEDS[0],'tree')
    except RuntimeError as e:assert 'output tree differs' in str(e);results['tree_divergence_rejected']=True
    else:raise AssertionError('tree divergence accepted')
results['synthetic_only']=True
put(T/'synthetic-receipt.json',results);print(json.dumps(results,sort_keys=True))
