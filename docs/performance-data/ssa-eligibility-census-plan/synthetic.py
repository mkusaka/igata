#!/usr/bin/env python3
"""Mock-only end-to-end driver, parser, projection and strict rejection witnesses."""
import copy,contextlib,importlib.util,io,json,os,sys,tempfile,time
from pathlib import Path
import observer_gate as g
import run
import guard
from guard import sha,put

checks=[]
def check(name,fn):
    fn();checks.append(name)
def reject(name,fn):
    try:fn()
    except (ValueError,AssertionError,KeyError,RuntimeError):checks.append(name);return
    raise AssertionError('negative unexpectedly accepted: '+name)
def stmt(dst,rhs,kind,start=0):
    t=f'x[{dst}]={rhs};\n';return dict(dst=dst,kind=kind,start=start,end=start+len(t.encode()),text=t)
def region(stmts,*,ops=3,integer=True,ordinal=0,epoch=0,block=0,gap=False,identity=0):
    return dict(ordinal=ordinal,epoch=epoch,block=block,boundary='external',ops=ops,integer_provenance=integer,gap=gap,skipped_identity=identity,statements=stmts)
def add(a,b,w=32):return f'({a} as u{w}).wrapping_add({b} as u{w}) as u64'
def fixture(opaque=False):
    if opaque:
        a=region([stmt(1,add('x[0]','1u64'),'term')]);a['boundary']='unsupported'
        r=region([stmt(0,'(x[0] as u32).wrapping_mul(x[1] as u32) as u64','term',a['statements'][0]['end']+20)],ordinal=1,epoch=1);r['boundary']='unsupported'
        return {'id':1,'status':'lowered','slots':4,'regions':[a,r]}
    else:
        a=stmt(2,add('x[0]','x[1]'),'term');b=stmt(0,'x[2]','slot',a['end'])
        c=stmt(3,'18446744073709551615u64','bits',b['end']);d=stmt(2,add('x[0]','x[2]',64),'term',c['end'])
        r=region([a,b,c,d],ops=8,identity=1)
    return {'id':1,'status':'lowered','slots':4,'regions':[r]}
def records(dest,opaque=False):
    put(dest/'header.json',{'imports':1,'bodies':2,'funcs':3,'relaxed':False})
    put(dest/'f1.json',fixture(opaque));put(dest/'f2.json',{'id':2,'status':'validated_skipped','regions':[]})
def equal(a,b):assert a==b,(a,b)
def model_value(node,frame,versions=None):
    k=node[0]
    if k in ('slot','input'):return frame[node[1]]
    if k=='lit':return node[1]
    if k=='v':return versions[node[1]]
    return (model_value(node[2],frame,versions)+model_value(node[3],frame,versions))&((1<<node[1])-1)
def projection_witness():
    seq=[(2,g.parse_expr(add('x[0]','x[1]'),4)),(0,('slot',2)),(3,('lit',g.MAX_U64)),(2,g.parse_expr(add('x[0]','x[2]',64),4))]
    original=[0x100000000,7,100,99];old=original.copy();versions={};vals=[]
    for dst,expr in seq:
        old[dst]=model_value(expr,old)
        node=g.remap(expr,versions);vals.append(model_value(node,original,vals));versions[dst]=len(vals)-1
    new=original.copy()
    for dst,i in sorted(versions.items()):new[dst]=vals[i]
    equal(old,new);equal(new,[7,7,14,g.MAX_U64])
    # Old overwritten scratch and immutable reads must not become late original slot reads.
    assert model_value(seq[-1][1],original)!=new[2]
    p=g.projection(seq);equal(p['new_writebacks'],3);equal(p['new_bindings'],4);equal(p['old_add_nodes'],2);equal(p['old_add32_nodes'],1);equal(p['old_add64_nodes'],1);equal(p['old_literals'],1)
    assert p['projected_bytes']>0
check('immutable_versions_complete_scratch_high_bits',projection_witness)
check('nested_exact_width',lambda:equal(g.render(g.parse_expr(add(add('x[0]','x[1]'),'x[2]',64),4)),add(add('x[0]','x[1]'),'x[2]',64)))
for n,s in [('wrong_width','(x[0] as u32).wrapping_add(x[1] as u64) as u64'),('truncated',add('x[0]','x[1]')[:-1]),('opaque','rt.call(x[0])'),('wrong_slot','x[4]'),('bad_literal','18446744073709551616u64'),('noncanonical','01u64'),('signed','(x[0] as i32).wrapping_add(x[1] as i32) as u64')]:
    reject(n,lambda s=s:g.parse_expr(s,4))
simple=region([stmt(0,'x[1]','slot')])
def assert_true(ok):assert ok
check('hypothetical_larger_region_retained',lambda:assert_true(g.region(simple,4,0)['net_bytes']>0))
for n,r,why in [('empty_identity',region([],identity=1),'empty'),('cap',region([stmt(0,'x[1]','slot')],ops=17),'region_limit'),
('noninteger',region([stmt(0,'x[1]','slot')],integer=False),'unproven_integer'),
('choice',region([stmt(0,'if x[1]!=0 {x[2]} else {x[3]}','choice')]),'unsupported_kind'),
('opaque_expr',dict(fixture(True)['regions'][1],ordinal=0),'unsupported_expression')]:
    check(n,lambda r=r,why=why:equal(g.region(r,4,0)['reason'],why))
aa=stmt(0,'x[1]','slot');bb=stmt(2,'x[0]','slot',aa['end']+2)
check('nonassignment_gap',lambda:equal(g.region(region([aa,bb],gap=True),4,0)['reason'],'noncontiguous'))
reject('false_gap',lambda:g.region(region([aa,bb]),4,0))
reject('overlapping_span',lambda:g.region(region([aa,stmt(2,'x[0]','slot',1)]),4,0))
reject('wrong_region_ordinal',lambda:g.region(region([aa],ordinal=1),4,0))
reject('wrong_assignment_destination',lambda:g.region(region([dict(aa,dst=4)]),4,0))
reject('wrong_assignment_size',lambda:g.region(region([dict(aa,end=99)]),4,0))
class MockRunner:
    def __init__(self,scratch,out,paths):
        self.scratch=scratch;self.out=out;self.steps=[];self.mutate=MUTATE;self.oom=10;self.start=self.observe();self.deadline=time.monotonic()+30
    def observe(self):return {'fs_free':12<<30,'mem_available':8<<30,'fs_used':0,'cgroup_headroom':None,'cgroup_oom':None if self.mutate=='oom_unavailable' else self.oom,'cgroup_oom_kill':2,'system_oom_kill':4,'oom_cgroup_dev':1,'oom_cgroup_inode':12}
    def allowed(self,o):return guard.Runner.allowed(self,o)
    def run(self,name,args,cwd=None,env=None,timeout=420,target_limit=None,expected_exit=0):
        initial=self.observe();raw=self.scratch/(name+'.raw');raw.write_bytes(b'')
        if name=='observer-worktree':
            dest=Path(args[-2]);dest.mkdir()
            for p in pins['candidate_source']:
                path=dest/p;path.parent.mkdir(parents=True,exist_ok=True);path.symlink_to(LOCAL/'new'/p)
            for p in pins['unchanged_source']:
                path=dest/p;path.parent.mkdir(parents=True,exist_ok=True);path.symlink_to(REPO/p)
        elif len(args)>1 and args[1]=='compile':
            project=Path(args[args.index('-o')+1]);probe='IGATA_SSA_CENSUS_DIR' in env
            if expected_exit:
                raw.write_bytes(b'igata: type mismatch: expected i32, found i64 (at offset 0x11)\n')
                if self.mutate=='invalid' and probe:(project/'unchanged-sentinel.txt').write_bytes(b'changed')
            else:
                project.mkdir();(project/'src').mkdir();(project/'src/lib.rs').write_text(' '*2048)
                if probe:
                    records(Path(env['IGATA_SSA_CENSUS_DIR']),opaque=name.startswith('opaque-'))
                    if self.mutate=='tree' and name.startswith('mpy-full-module-auto'):(project/'src/lib.rs').write_text('different')
                    if self.mutate=='worker' and name.startswith('mpy-full-module-1-'):
                        p=Path(env['IGATA_SSA_CENSUS_DIR'])/'f1.json';d=json.loads(p.read_text());d['regions'][0]['ops']+=1;p.write_text(json.dumps(d))
        else:pass
        if self.mutate=='oom' and name=='mpy-full-module-auto-B':self.oom+=1
        receipt={'name':name,'exit':expected_exit,'guard':None,'raw_log_sha256':sha(raw),'initial':initial,'final':self.observe()}
        if self.mutate=='child' and name=='mpy-full-module-auto-B':receipt['exit']=1
        if self.mutate=='guard' and name=='mpy-full-module-auto-B':receipt['guard']={'synthetic':True}
        self.steps.append(receipt)
        return receipt,raw
    def build(self,name,src,target,expected_commit,expected_tree,env,flags):
        target.mkdir();binary=target/'igata';binary.write_text('mock-only-'+name)
        result={'binary_sha256':sha(binary),'commit':expected_commit,'tree':expected_tree,'actual_root_compiled':True,'fresh_target':True,'target_disk_bytes':1}
        dest=self.out/(name+'-build.json');put(dest,result);return binary,dest,result

def full_mock(root,mutate=None):
    global MUTATE
    MUTATE=mutate
    baseline=root/'baseline';baseline.mkdir()
    for n in pins['baseline_source']:
        p=baseline/n;p.parent.mkdir(parents=True,exist_ok=True);p.symlink_to(LOCAL/'old'/n)
    for n in pins['unchanged_source']:
        p=baseline/n;p.parent.mkdir(parents=True,exist_ok=True);p.symlink_to(REPO/n)
    material=root/'materials';material.mkdir()
    for n in run.MATERIALS:
        if n=='synthetic-receipt.json':(material/n).write_text('{}\n')
        else:(material/n).symlink_to(LOCAL/n)
    put(material/'materials-sha256.json',{n:sha(material/n) for n in run.MATERIALS})
    scratch=root/'scratch';out=root/'out'
    def mock_git(src,*args):
        other=src!=baseline;spec=args[-1]
        if spec=='HEAD':return 'c'*64 if other else pins['remote_baseline']
        if spec=='HEAD^{tree}':return pins['candidate_tree'] if other else pins['baseline_tree']
        if args[0]=='status':return ''
        raise AssertionError('unexpected mock Git argv')
    def mock_acquire(runner,name,url,path,digest):
        f=next(x for x in pins['fixtures'].values() if x['sha256']==digest)
        with path.open('wb') as file:file.truncate(f['bytes'])
    old=(run.Runner,run.git,run.tools,run.acquire,run.apply_and_commit,sys.argv)
    run.Runner=MockRunner;run.git=mock_git;run.tools=lambda *args: ({},{})
    run.acquire=mock_acquire;run.apply_and_commit=lambda *args:'c'*64
    sys.argv=['run.py','--baseline-source',str(baseline),'--materials',str(material),'--scratch',str(scratch),'--out',str(out)]
    log=io.StringIO()
    try:
        with contextlib.redirect_stdout(log):
            if mutate is not None:
                try:run.main()
                except (ValueError,AssertionError):pass
                else:raise AssertionError('mutated full driver unexpectedly completed')
                require_failure=not (out/'completion.json').exists() and (out/'first-failure.json').is_file()
                assert require_failure and 'IGATA_SSA_CENSUS_VERIFIED ' not in log.getvalue()
            else:run.main()
    finally:run.Runner,run.git,run.tools,run.acquire,run.apply_and_commit,sys.argv=old
    if mutate is not None:return
    # The final post-upload gate also consumes the exact complete mock artifacts.
    spec=importlib.util.spec_from_file_location('success_report',LOCAL/'success-report.py');rep=importlib.util.module_from_spec(spec);spec.loader.exec_module(rep)
    with contextlib.redirect_stdout(log):final=rep.verify(out)
    equal(final['generation_processes'],56);equal(final['cells'],28);assert final['oom_counter_guard'] is True
    text=log.getvalue();equal(text.count('IGATA_SSA_CENSUS_CELL '),28);equal(text.count('IGATA_SSA_CENSUS_COMPLETE '),1);equal(text.count('IGATA_SSA_CENSUS_SCOPE '),10)
    rows=[run.read(out/(run.key(c)+'-cell.json')) for c in run.cells()];identity=run.read(out/'identity.json')['compiler_sha256']
    for name,change in (
        ('missing_cell',lambda x:x.pop()),
        ('duplicate_cell',lambda x:x.insert(1,copy.deepcopy(x[0]))),
        ('wrong_compiler',lambda x:x[0]['compiler_sha256'].update(A='0'*64)),
        ('signed_delta_tamper',lambda x:x[0].update(hypothetical_rust_bytes=1)),
        ('worker_observer_tamper',lambda x:x[1]['observer']['totals'].update(ops=999)),
        ('invalid_rollback_tamper',lambda x:x[-1].update(expected_validation_error=False))):
        modified=copy.deepcopy(rows);change(modified);reject(name,lambda:run.verify_cells(modified,identity))
    resource=out/'resource-summary.json';manifest=out/'artifact-manifest.json';original_resource=resource.read_bytes();original_manifest=manifest.read_bytes()
    r=json.loads(original_resource);r['final']['system_oom_kill']+=1;resource.write_text(json.dumps(r));m=json.loads(original_manifest);m['files'][resource.name]=sha(resource);m['bytes_before_manifest']+=resource.stat().st_size-len(original_resource);manifest.write_text(json.dumps(m))
    reject('post_upload_oom_receipt_tamper',lambda:rep.verify(out));resource.write_bytes(original_resource);manifest.write_bytes(original_manifest)
    completion=out/'completion.json';original_completion=completion.read_bytes();v=json.loads(original_completion);v['workloads'][0]['hypothetical_rust_bytes']+=1;completion.write_text(json.dumps(v));m=json.loads(original_manifest);m['files'][completion.name]=sha(completion);m['bytes_before_manifest']+=completion.stat().st_size-len(original_completion);manifest.write_text(json.dumps(m))
    reject('post_upload_numeric_summary_tamper',lambda:rep.verify(out));completion.write_bytes(original_completion);manifest.write_bytes(original_manifest)
    p=out/'mpy-full-module-auto-per-body.json';p.write_text('[]\n')
    reject('post_upload_body_tamper',lambda:rep.verify(out))
    checks.append('full_mock_56_generations_28_cells_post_upload')
if __name__=='__main__':
    LOCAL=Path(__file__).resolve().parent;REPO=Path(os.environ['IGATA_SYNTHETIC_REFERENCE']).resolve()
    pins=run.read(LOCAL/'source-pins.json')
    with tempfile.TemporaryDirectory(prefix='ssa-record-mock-',dir=LOCAL) as s:
        root=Path(s);records(root)
        summary,bodies=g.private_records(root);equal(summary['totals']['lowered'],1);equal(summary['totals']['validated_skipped'],1);checks.append('exact_private_body_coverage')
        p=root/'f2.json';old=p.read_text();p.unlink();reject('missing_body_ordinal',lambda:g.private_records(root));p.write_text(old)
        p.write_text('{"id":2,"id":2,"status":"validated_skipped","regions":[]}');reject('duplicate_json_field',lambda:g.private_records(root));p.write_text(old)
        (root/'f8.json').write_text(old);reject('unexpected_body_ordinal',lambda:g.private_records(root));(root/'f8.json').unlink()
        x=root/'f1.json';body=json.loads(x.read_text());r=copy.deepcopy(body['regions'][0]);r['ordinal']=1;r['epoch']=1;body['regions'].append(r);x.write_text(json.dumps(body))
        reject('overlap_across_regions',lambda:g.private_records(root))
    with tempfile.TemporaryDirectory(prefix='ssa-oom-counter-mock-',dir=LOCAL) as q:
        root=Path(q);cg=root/'cg';cg.mkdir();group=cg/'own';group.mkdir()
        proc=root/'self-cgroup';proc.write_text('0::/own\n');vm=root/'vmstat';vm.write_text('oom_kill 2\n')
        events=group/'memory.events';events.write_text('low 0\noom 3\noom_kill 1\n')
        old=guard.oom_observation(proc,cg,vm);assert all(type(old[k]) is int for k in guard.OOM_KEYS)
        check('oom_stable_actual_counter_parser',lambda:assert_true(guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom 4\noom_kill 1\n')
        check('oom_increment_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom 2\noom_kill 1\n')
        check('oom_decrease_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom 3\noom_kill 2\n')
        check('oom_kill_increment_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom 3\noom_kill 1\n');vm.write_text('oom_kill 3\n')
        check('system_oom_increment_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        vm.write_text('oom_kill 2\n');events.write_text('oom 3\n')
        check('missing_required_counter_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom 3\noom 3\noom_kill 1\n')
        check('duplicate_counter_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom invalid\noom_kill 1\n')
        check('malformed_counter_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        events.write_text('oom 3\noom_kill 1\n');proc.write_text('0::/absent\n')
        check('unavailable_cgroup_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,guard.oom_observation(proc,cg,vm))))
        proc.write_text('0::/own\n');check('cgroup_identity_change_fails_closed',lambda:assert_true(not guard.oom_unchanged(old,dict(old,oom_cgroup_inode=old['oom_cgroup_inode']+1))))
    for mutation in (None,'tree','worker','child','guard','invalid','oom','oom_unavailable'):
        with tempfile.TemporaryDirectory(prefix='ssa-driver-mock-',dir=LOCAL) as s:
            full_mock(Path(s),mutation)
        if mutation is not None:checks.append('full_mock_reject_'+mutation)
    print(json.dumps({'scope':'synthetic private records, parser, hypothetical projection and actual Python orchestration with all child processes/toolchain mocked','checks':checks,'count':len(checks),'actual_compiler_or_runtime':False,'actual_performance':False,'candidate_adopted':False},sort_keys=True))
