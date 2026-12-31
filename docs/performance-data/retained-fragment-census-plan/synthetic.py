#!/usr/bin/env python3
"""No real compiler/tool/network operation: strict numeric observer and complete mocked driver."""
import base64,copy,contextlib,importlib.util,io,json,os,sys,tempfile,time,subprocess,stat
from pathlib import Path
import guard
from guard import sha,put
import retention_gate as g
import run
checks=[]
def ok(name,fn):fn();checks.append(name)
def reject(name,fn):
    try:fn()
    except (ValueError,AssertionError,KeyError,RuntimeError,TypeError):checks.append(name);return
    raise AssertionError('negative unexpectedly accepted: '+name)
def yes(x):assert x
def eq(a,b):assert a==b,(a,b)
def ts(n,c):return dict(len=n,cap=c)
def header(jobs):return {'imports':0,'bodies':2,'funcs':2,'jobs':jobs,'shards':0,'split':128,'guided':False,'relaxed':False}
def plan(jobs,invalid=False):
    workers=min(jobs,3,2);serial=workers<2
    attempt=[0] if invalid and serial else [0,1];errors=attempt if invalid else []
    return {'ordinals':[0,1],'encoded_sizes':[5004,5004],'jobs':jobs,'workers':workers,'encoded_bytes':10008,'encoded_budget':min(jobs,8)*256*1024,
            'groups':[] if serial else [[0],[1]],'attempted_or_sorted_results':attempt,'error_ordinals':errors,'success':not invalid,
            'joined_result_vec_capacity':0 if serial else 2,'joined_result_item_bytes':0 if serial else 96,'joined_result_descriptor_bytes':0 if serial else 192}
def body(i,jobs):
    function=ts(32+i*16,64+i*32+(16 if jobs==1 else 0));shared=None if i==0 else ts(8,16);groups=[] if i==0 else [ts(16,32)]
    items=[function]+([shared] if shared is not None else [])+groups;desc=len(groups)*24
    return {'ordinal':i,'slots':4,'function':function,'shared_leaf':shared,'groups':groups,'group_vec_capacity':len(groups),'string_descriptor_size':24,
            'group_descriptor_bytes':desc,'payload_len':sum(x['len'] for x in items),'payload_cap':sum(x['cap'] for x in items)}
def completed(jobs):
    rows=[body(i,jobs) for i in range(2)];points=[];outdesc=192
    for i in range(3):
        rem=sum(x['payload_cap'] for x in rows[i:]);desc=sum(x['group_descriptor_bytes'] for x in rows[i:])
        root=ts(32+i*10,64+i*32);support=ts(10+i*2,32);dispatch=ts(4+i*2,16)
        parts=[{'present':i>0,'staged_len':i*32,'writer_cap':8192 if i else 0},{'present':False,'staged_len':0,'writer_cap':0}]
        now=rows[i-1] if i else {'payload_cap':0,'group_descriptor_bytes':0}
        lower=rem+desc+outdesc+root['cap']+support['cap']+dispatch['cap']+sum(p['writer_cap'] for p in parts)
        points.append({'consumed':i,'remaining_payload_cap':rem,'remaining_group_descriptor_bytes':desc,'output_descriptor_bytes':outdesc,
                       'root':root,'support':support,'dispatchers':dispatch,'source_parts':parts,
                       'tracked_inventory_lower':lower,'consuming_body_payload_upper':now['payload_cap'],'consuming_body_descriptor_upper':now['group_descriptor_bytes'],
                       'tracked_inventory_upper':lower+now['payload_cap']+now['group_descriptor_bytes']})
    return {'first':0,'body_count':2,'output_vec_capacity':2,'lowered_descriptor_size':96,'output_descriptor_bytes':192,'bodies':rows,'points':points}
def records(root,jobs,invalid=False):
    put(root/'header.json',header(jobs));put(root/'plan-0.json',plan(jobs,invalid))
    if not invalid:put(root/'completed-0.json',completed(jobs))
class PhysicalGuardFailure(BaseException):
    """Never count a capacity-aborted synthetic run as an intentional negative."""
def physical_guard(root,first=False):
    global PEAK,MIN_TMP,MIN_NORMAL,MIN_RAM
    tmp=os.statvfs('/tmp');normal=os.statvfs('/workspace')
    free=tmp.f_bavail*tmp.f_frsize;regular=normal.f_bavail*normal.f_frsize
    ram=int(next(line.split()[1] for line in open('/proc/meminfo') if line.startswith('MemAvailable:')))*1024
    target=LOCAL if SMALL else root
    used=sum(p.lstat().st_blocks*512 for p in target.rglob('*') if not p.is_symlink())
    require_free=4294967296+((10 if SMALL else 12) if first else 8)*1024**2
    cap=(1 if SMALL else 3)*1024**2
    PEAK=max(PEAK,used);MIN_TMP=min(MIN_TMP,free);MIN_NORMAL=min(MIN_NORMAL,regular);MIN_RAM=min(MIN_RAM,ram)
    if not (free>=require_free and regular>=4509715661 and ram>=4294967296 and used<=cap):
        raise PhysicalGuardFailure(f'synthetic physical capacity guard: tmp={free} normal={regular} ram={ram} allocated={used} cap={cap}')
def source_content(root,side):
    for n,h in {**pins['baseline_source'],**pins['unchanged_source']}.items():
        f=root/n;f.parent.mkdir(parents=True,exist_ok=True)
        if SMALL and side=='candidate' and n in pins['unchanged_source']:
            old=root.parent.parent/'baseline'/n
            yes(old.is_file() and not old.is_symlink());eq(sha(old),h);f.symlink_to(old)
        else:
            b=subprocess.check_output(['git','-C',REPO,'show',LOCAL_BASE+':'+n]);f.write_bytes(b)
        eq(sha(f),h);physical_guard(root.parent)
    if side=='candidate':
        patch=root/'.observer.patch';patch.write_bytes(base64.b64decode((LOCAL/'observer.patch.b64').read_text().strip(),validate=True))
        eq(sha(patch),pins['patch_sha256'])
        subprocess.run(['git','apply','--check','--whitespace=error-all',str(patch)],cwd=root,check=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        subprocess.run(['git','apply','--whitespace=error-all',str(patch)],cwd=root,check=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        patch.unlink();physical_guard(root.parent)
        for n,h in {**pins['candidate_source'],**pins['unchanged_source']}.items():eq(sha(root/n),h)
    physical_guard(root.parent)
class MockRunner:
    def __init__(self,scratch,out,paths):
        self.scratch=scratch;self.out=out;self.steps=[];self.mutate=MUTATE;self.oom=0;self.start=self.observe();self.deadline=time.monotonic()+40
    def observe(self):
        physical_guard(self.scratch.parent)
        return {'fs_free':12<<30,'fs_used':0,'mem_available':8<<30,'cgroup_headroom':None,'cgroup_oom':None if self.mutate=='oom_unavailable' else self.oom,'cgroup_oom_kill':0,'system_oom_kill':0,'oom_cgroup_dev':1,'oom_cgroup_inode':15}
    def allowed(self,x):return guard.Runner.allowed(self,x)
    def run(self,name,args,cwd=None,env=None,timeout=420,target_limit=None,expected_exit=0):
        initial=self.observe();raw=self.scratch/(name+'.raw');raw.write_bytes(b'')
        if name=='observer-worktree':
            dest=Path(args[-2]);dest.mkdir();source_content(dest,'candidate')
        elif len(args)>1 and args[1]=='compile':
            project=Path(args[args.index('-o')+1]);probe='IGATA_RETENTION_CENSUS_DIR' in env;priv=Path(env['IGATA_RETENTION_CENSUS_DIR']) if probe else None
            jobs=int(args[args.index('--jobs')+1]) if '--jobs' in args else 4
            if expected_exit:
                eq(expected_exit,1);yes((project/'unchanged-sentinel.txt').is_file())
                if name.startswith('invalid-'):
                    eq((project/'.igata-generated').read_bytes(),b'1\n')
                    raw.write_bytes(b'igata: type mismatch: expected i32, found i64 (at offset 0x20)\n')
                    if probe:
                        records(priv,jobs,True)
                        if self.mutate=='error_order' and jobs==4:
                            f=priv/'plan-0.json';q=json.loads(f.read_text());q['error_ordinals']=[1,0];f.write_text(json.dumps(q))
                    if self.mutate=='rollback' and probe:(project/'unchanged-sentinel.txt').write_bytes(b'changed')
                    if self.mutate=='wrong_error' and probe:raw.write_bytes(b'igata: different unrelated error\n')
                else:
                    yes(not (project/'.igata-generated').exists())
                    raw.write_bytes(b'igata: refusing to overwrite an unrelated directory\n')
                    if self.mutate=='unrelated' and probe:records(priv,jobs,True)
            else:
                project.mkdir();(project/'src').mkdir();(project/'src/lib.rs').write_text(' '*2048)
                if probe:
                    records(priv,jobs)
                    if self.mutate=='tree' and name.startswith('mpy-full-module-auto'):(project/'src/lib.rs').write_text('different')
                    if self.mutate=='worker' and name.startswith('mpy-full-module-1'):
                        p=priv/'plan-0.json';q=json.loads(p.read_text());q['workers']=2;p.write_text(json.dumps(q))
                    if self.mutate=='suffix' and name.startswith('mpy-full-module-auto'):
                        p=priv/'completed-0.json';q=json.loads(p.read_text());q['points'][1]['remaining_payload_cap']+=1;p.write_text(json.dumps(q))
        if self.mutate=='oom' and name=='mpy-full-module-auto-B':self.oom+=1
        receipt={'name':name,'exit':expected_exit,'guard':None,'raw_log_sha256':sha(raw),'initial':initial,'final':self.observe()}
        if self.mutate=='child' and name=='mpy-full-module-auto-B':receipt['exit']=1
        if self.mutate=='guard' and name=='mpy-full-module-auto-B':receipt['guard']={'synthetic':True}
        self.steps.append(receipt);return receipt,raw
    def build(self,name,src,target,expected_commit,expected_tree,env,flags):
        target.mkdir();binary=target/'igata';binary.write_text('mock-only-'+name)
        result={'binary_sha256':sha(binary),'commit':expected_commit,'tree':expected_tree,'actual_root_compiled':True,'fresh_target':True,'target_disk_bytes':1}
        dest=self.out/(name+'-build.json');put(dest,result);return binary,dest,result
def full_mock(root,mutate=None):
    global MUTATE
    MUTATE=mutate
    baseline=root/'baseline';baseline.mkdir();source_content(baseline,'baseline')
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
        raise AssertionError('unexpected mock Git command')
    def mock_acquire(runner,name,url,path,digest):
        f=next(x for x in pins['fixtures'].values() if x['sha256']==digest)
        with path.open('wb') as f2:f2.truncate(f['bytes'])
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
                else:raise AssertionError('mutated full driver unexpectedly completed '+mutate)
                yes(not (out/'completion.json').exists() and (out/'first-failure.json').is_file() and 'IGATA_RETENTION_CENSUS_VERIFIED ' not in log.getvalue())
            else:run.main()
    finally:run.Runner,run.git,run.tools,run.acquire,run.apply_and_commit,sys.argv=old
    if mutate is not None:return
    spec=importlib.util.spec_from_file_location('success_report',LOCAL/'success-report.py');rep=importlib.util.module_from_spec(spec);spec.loader.exec_module(rep)
    with contextlib.redirect_stdout(log):final=rep.verify(out)
    eq(final['generation_processes'],60);eq(final['cells'],30);eq(final['serial_parallel_same_first_error'],True)
    text=log.getvalue();eq(text.count('IGATA_RETENTION_CENSUS_CELL '),30);eq(text.count('IGATA_RETENTION_CENSUS_COMPLETE '),1);eq(text.count('IGATA_RETENTION_CENSUS_SCOPE '),25)
    rows=[run.read(out/(run.key(c)+'-cell.json')) for c in run.cells()];identity=run.read(out/'identity.json')['compiler_sha256']
    yes(rows[0]['observer']['totals']['payload_cap_total']!=rows[1]['observer']['totals']['payload_cap_total'])
    for name,change in [('missing_cell',lambda x:x.pop()),('duplicate_cell',lambda x:x.insert(1,copy.deepcopy(x[0]))),
                        ('wrong_compiler',lambda x:x[0]['compiler_sha256'].update(A='0'*64)),
                        ('wrong_error_branch',lambda x:x[-2]['error_observer'].update(errors=[1,0])),
                        ('wrong_rollback',lambda x:x[-1].update(intended_error=False))]:
        mutated=copy.deepcopy(rows);change(mutated);reject(name,lambda:run.verify_cells(mutated,identity))
    manifest=out/'artifact-manifest.json';orig_manifest=manifest.read_bytes()
    def coherent_tamper(path,mutate):
        raw=path.read_bytes();obj=json.loads(raw);mutate(obj);path.write_text(json.dumps(obj))
        m=json.loads(orig_manifest);m['files'][path.name]=sha(path);m['bytes_before_manifest']+=path.stat().st_size-len(raw);manifest.write_text(json.dumps(m))
        return raw
    resource=out/'resource-summary.json';old_res=coherent_tamper(resource,lambda x:x['final'].update(system_oom_kill=1))
    reject('post_upload_oom_tamper',lambda:rep.verify(out));resource.write_bytes(old_res);manifest.write_bytes(orig_manifest)
    completion=out/'completion.json';old_completion=coherent_tamper(completion,lambda x:x['scopes'][0]['totals'].update(peak_payload_cap_total=0))
    reject('post_upload_scope_tamper',lambda:rep.verify(out));completion.write_bytes(old_completion);manifest.write_bytes(orig_manifest)
    path=out/'mpy-full-module-auto-batch-summary.json';path.write_text('[]\n')
    reject('post_upload_batch_tamper',lambda:rep.verify(out))
    checks.append('full_mock_60_generations_30_cells_post_upload_25_scopes')
if __name__=='__main__':
    LOCAL=Path(__file__).resolve().parent;REPO=str(Path(os.environ['IGATA_SYNTHETIC_REFERENCE']).resolve());LOCAL_BASE=os.environ['IGATA_SYNTHETIC_LOCAL_BASE']
    SMALL=os.environ.get('IGATA_SYNTHETIC_SMALL_SEQUENTIAL')=='1'
    PEAK=0;MIN_TMP=MIN_NORMAL=MIN_RAM=1<<62;physical_guard(LOCAL,first=True)
    pins=run.read(LOCAL/'source-pins.json')
    eq(subprocess.check_output(['git','-C',REPO,'rev-parse',LOCAL_BASE+'^{tree}'],text=True).strip(),pins['baseline_tree'])
    with tempfile.TemporaryDirectory(prefix='retention-private-mock-',dir=LOCAL) as d:
        root=Path(d);records(root,4);summary,batches=g.valid_records(root,'4');eq(summary['totals']['parallel_batches'],1);checks.append('exact_complete_numeric_batch')
        for name,file,change in [('wrong_worker','plan-0.json',lambda x:x.update(workers=1)),('duplicate_group','plan-0.json',lambda x:x.update(groups=[[0],[0]])),
          ('wrong_encoded','plan-0.json',lambda x:x.update(encoded_bytes=1)),('ordinal_overlap','completed-0.json',lambda x:x['bodies'][1].update(ordinal=0)),
          ('bad_capacity','completed-0.json',lambda x:x['bodies'][0]['function'].update(cap=1)),('wrong_suffix','completed-0.json',lambda x:x['points'][1].update(remaining_payload_cap=999)),
          ('wrong_inventory','completed-0.json',lambda x:x['points'][1].update(tracked_inventory_upper=0)),('missing_checkpoint','completed-0.json',lambda x:x['points'].pop())]:
            p=root/file;old=p.read_text();x=json.loads(old);change(x);p.write_text(json.dumps(x));reject(name,lambda:g.valid_records(root,'4'));p.write_text(old)
        (root/'unexpected.json').write_text('{}');reject('unexpected_file',lambda:g.valid_records(root,'4'))
    for jobs in (1,4):
        with tempfile.TemporaryDirectory(prefix='retention-error-mock-',dir=LOCAL) as d:
            root=Path(d);records(root,jobs,True);g.invalid_records(root,str(jobs));checks.append('exact_error_branch_'+str(jobs))
    # Full driver tests run sequentially; mock filesystem and source copies are fresh and disposable.
    for mutate in (None,'tree','worker','suffix','child','guard','rollback','wrong_error','error_order','unrelated','oom','oom_unavailable'):
        with tempfile.TemporaryDirectory(prefix='retention-driver-mock-',dir=LOCAL) as d:full_mock(Path(d),mutate)
        if mutate is not None:checks.append('full_mock_reject_'+mutate)
    print(json.dumps({'scope':'pure synthetic numeric records and full actual Python orchestration, all compiler/tool/network child operations mocked','checks':checks,'count':len(checks),'actual_compiler_runtime':False,'actual_performance':False,'candidate_adopted':False,'mock_peak_allocated_bytes':PEAK,'mock_mode':'small_sequential_total_including_material' if SMALL else 'original_default','physical_guard':{'start_tmp_margin_MiB':10 if SMALL else 12,'continuous_tmp_margin_MiB':8,'allocated_cap_bytes':(1 if SMALL else 3)*1024**2,'minimum_tmp_free':MIN_TMP,'minimum_normal_free':MIN_NORMAL,'minimum_ram_available':MIN_RAM}},sort_keys=True))
