"""Mock actual functional matrix/test orchestration with no files or child execution."""
import argparse,copy,hashlib,json,stat,subprocess,types
from pathlib import Path,PurePosixPath
from unittest.mock import patch
import contract,guard,run

class Node:
    def __init__(self,kind,data,ino,time):
        self.kind=kind;self.data=data;self.ino=ino;self.time=time
        self.mode=(stat.S_IFDIR|0o755) if kind=='dir' else (stat.S_IFREG|0o644) if kind=='file' else (stat.S_IFLNK|0o777)
class FS:
    def __init__(self):self.nodes={};self.next=1;self.clock=1000
    def put(self,p,kind,data=b''):
        self.clock+=1;self.nodes[str(p)]=Node(kind,data,self.next,self.clock);self.next+=1
    def path(self,p):return V(self,str(p))
class Sink:
    def __init__(self,p):self.p=p;self.data=b''
    def __enter__(self):return self
    def write(self,b):self.data+=b;return len(b)
    def __exit__(self,*args):
        if args[0] is None:self.p.fs.put(self.p,'file',self.data)
class V:
    def __init__(self,fs,p):self.fs=fs;self.p=PurePosixPath(p)
    def __str__(self):return self.p.as_posix()
    def __eq__(self,other):return isinstance(other,V) and self.fs is other.fs and self.p==other.p
    def __fspath__(self):return str(self)
    def __truediv__(self,k):return self.fs.path(self.p/k)
    @property
    def name(self):return self.p.name
    @property
    def suffix(self):return self.p.suffix
    @property
    def parts(self):return self.p.parts
    def relative_to(self,root):return self.p.relative_to(root.p)
    def exists(self):return str(self) in self.fs.nodes
    def resolve(self):return self
    def absolute(self):return self
    def read_text(self):return self.read_bytes().decode()
    def write_bytes(self,b):self.fs.put(self,'file',b);return len(b)
    def mkdir(self,exist_ok=False):
        if self.exists() and not exist_ok:raise FileExistsError()
        if not self.exists():self.fs.put(self,'dir')
    def open(self,mode):
        assert mode=='xb' and not self.exists();return Sink(self)
    def read_bytes(self):return self.fs.nodes[str(self)].data
    def lstat(self):
        n=self.fs.nodes[str(self)];return types.SimpleNamespace(st_dev=1,st_ino=n.ino,st_mode=n.mode,st_size=len(n.data),st_mtime_ns=n.time,st_ctime_ns=n.time,st_nlink=1)
    def iterdir(self):
        return [self.fs.path(p) for p in self.fs.nodes if PurePosixPath(p).parent==self.p]
def create_tree(fs,dst,fixture,scope):
    dst.mkdir();(dst/'src').mkdir()
    vals=[1,2,3,3,5,None,7] if scope=='full' else [1,2,None,None,None,None,None]
    if fixture=='relaxed':vals.append(8 if scope=='full' else None)
    data=[{'index':i,'source_start':i*100,'source_end':i*100+10,'emitted':v} for i,v in enumerate(vals,1)]
    for p,b in [(dst/'functions.json',json.dumps(data).encode()),(dst/'.igata-generated',b'1\n'),(dst/'src'/'part0.rs',b'fn leaf1(){}\nfn f2(){}\n')]:
        fs.put(p,'file',b)

def test_stdout(names):
    return ('running '+str(len(names))+' tests\n'+''.join('test '+n+' ... ok\n' for n in names)+'test result: ok. '+str(len(names))+' passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.01s\n').encode()

class Fake:
    def __init__(self,fs,defect=None):
        self.fs=fs;self.defect=defect;self.cli=0;self.test=0;self.calls=[]
    def check(self,live):pass
    def child(self,label,argv,env,cwd,timeout):
        self.calls.append(label)
        if label.startswith('test-'):
            group=list(contract.TESTS)[self.test];self.test+=1
            assert label=='test-'+group and timeout==240
            expected=contract.TESTS[group]
            stdout=test_stdout(expected)
            if self.defect=='test_ignored' and self.test==1:stdout=stdout.replace(b' ... ok',b' ... ignored',1)
            if self.defect=='test_unknown' and self.test==1:stdout=stdout.replace(expected[0].encode(),b'other',1)
            if self.defect=='test_count' and self.test==1:stdout=stdout.replace(b'running 4 tests',b'running 3 tests')
            if self.defect=='test_summary' and self.test==1:stdout+=b'test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.01s\n'
            return {'exit':0,'guard':None,'stdout':stdout,'stderr':b''}
        cell=contract.matrix()[self.cli];self.cli+=1
        assert label=='compile-%03d'%(self.cli-1) and timeout==120
        assert argv[1]=='compile' and argv[0]=='/mock/bin-'+cell.arm and argv[argv.index('--jobs')+1]==str(cell.jobs)
        dst=self.fs.path(argv[argv.index('-o')+1])
        if cell.phase=='first':
            create_tree(self.fs,dst,cell.fixture,cell.scope)
            if self.cli==2 and self.defect=='content':
                self.fs.put(dst/'src'/'part0.rs','file',b'fn leaf1(){}\nfn f2(){}\n//diff')
            if self.cli==2 and self.defect=='debug':
                b=json.loads((dst/'functions.json').read_bytes());b[0]['emitted']=99;self.fs.put(dst/'functions.json','file',json.dumps(b).encode())
            if self.cli==2 and self.defect=='leaf':
                self.fs.put(dst/'src'/'part0.rs','file',b'fn f2(){}')
            if self.cli==2 and self.defect=='symlink':
                self.fs.put(dst/'bad','symlink')
            if self.cli==2 and self.defect=='stage':
                self.fs.put(dst/'.igata-writing','dir')
            if self.cli==2 and self.defect=='marker':
                self.fs.put(dst/'.igata-generated','file',b'wrong')
            if self.cli==2 and self.defect=='mode':
                self.fs.nodes[str(dst/'src'/'part0.rs')].mode=stat.S_IFREG|0o600
        if cell.phase=='repeat' and self.cli==3:
            if self.defect=='mtime':self.fs.nodes[str(dst/'src'/'part0.rs')].time+=1
            if self.defect=='unrelated':self.fs.put(dst/'scratch-reuse-unrelated.txt','file',b'changed')
        if self.defect=='guard' and self.cli==1:return {'exit':0,'guard':'oom_change','stdout':b'','stderr':b''}
        if self.defect=='positive_exit' and self.cli==1:return {'exit':1,'guard':None,'stdout':b'','stderr':b''}
        if self.defect=='positive_output' and self.cli==1:return {'exit':0,'guard':None,'stdout':b'x','stderr':b''}
        if cell.phase=='reject':
            text=('igata: '+contract.NEG_KIND[cell.fixture]+' (at offset 0x30)\n').encode()
            if cell.arm=='B' and self.defect=='negative_error':text=text.replace(b'0x30',b'0x31')
            if self.defect=='negative_category':text=b'igata: wrong (at offset 0x30)\n'
            if self.defect=='negative_rollback':self.fs.put(dst/'src'/'part0.rs','file',b'changed')
            return {'exit':1,'guard':None,'stdout':b'','stderr':text}
        return {'exit':0,'guard':None,'stdout':b'','stderr':b''}

def exercise():
    fixture=contract.fixtures();assert len(fixture)==5
    def fake_run(defect):
        fs=FS();owned=fs.path('/mock');owned.mkdir();f=Fake(fs,defect)
        bins={x:fs.path('/mock/bin-'+x) for x in ('A','B')}
        for x,p in bins.items():fs.put(p,'file',x.encode())
        ids={x:hashlib.sha256(x.encode()).hexdigest() for x in bins}
        with patch.object(contract,'Path',fs.path),patch.object(run,'compact',lambda *x:None),patch.object(run,'digest_file',lambda p:hashlib.sha256(p.read_bytes()).hexdigest()):
            tests=run.tests(f,owned,owned/'test_target',{})
            cli,rows=run.generations(f,owned,{},bins,ids)
        assert (f.cli,f.test)==(104,6) and len(rows)==104
        return tests,cli
    tests,cli=fake_run(None);assert tests=={'selected_tests':13,'groups':6} and cli=={'tested_cli':104,'first':36,'repeat':36,'negative':32}
    defects=['content','debug','leaf','symlink','stage','marker','mode','mtime','unrelated','guard','positive_exit','positive_output','negative_error','negative_category','negative_rollback','test_ignored','test_unknown','test_count','test_summary']
    for bad in defects:
        try:fake_run(bad)
        except (ValueError,guard.Stop):pass
        else:raise AssertionError('mock unexpectedly accepted '+bad)
    # Strict resource controls, independently from the virtualized child boundary.
    guard.enforce(3*guard.G,10*guard.G,4*guard.G,True,0,[(256*guard.M,256*guard.M)])
    bads=[(3*guard.G+1,10*guard.G,4*guard.G,True,0,[]),(0,10*guard.G-1,4*guard.G,True,0,[]),(0,10*guard.G,4*guard.G-1,True,0,[]),(0,10*guard.G,4*guard.G,False,0,[]),(0,10*guard.G,4*guard.G,True,28*60,[]),(0,10*guard.G,4*guard.G,True,0,[(256*guard.M+1,256*guard.M)])]
    for args in bads:
        try:guard.enforce(*args)
        except guard.Stop:pass
        else:raise AssertionError('bad guard accepted')
    return {'mock_cli':104,'mock_selected_tests':13,'mock_rejected_controls':len(defects),'resource_accepts':1,'resource_refusals':len(bads),'actual_compiler_or_tests':False}

def hobj(typ,b):
    return hashlib.sha256(typ.encode()+b' '+str(len(b)).encode()+b'\0'+b).hexdigest()
def treehash(entries):
    root={}
    for path,value in entries.items():
        child=root;names=path.split('/')
        for n in names[:-1]:child=child.setdefault(n,{})
        assert names[-1] not in child;child[names[-1]]=value
    def build(node):
        rows=[]
        for name,v in sorted(node.items(),key=lambda kv:kv[0].encode()+(b'/' if type(kv[1]) is dict else b'')):
            mode,oid=('40000',build(v)) if type(v) is dict else v
            rows.append(mode.lstrip('0').encode()+b' '+name.encode()+b'\0'+bytes.fromhex(oid))
        return hobj('tree',b''.join(rows))
    return build(root)

def exercise_patch(original,entries,patch_json,testbytes):
    assert treehash(entries)==run.BASE_TREE
    def mock(defect):
        fs=FS();cand=fs.path('/candidate');cand.mkdir();(cand/'src').mkdir()
        mat=fs.path('/materials');mat.mkdir()
        for rel,raw in original.items():fs.put(cand/rel,'file',raw+(b'wrong' if defect=='old' and rel=='src/partition.rs' else b''))
        d=json.loads(patch_json)
        if defect=='scope':d['patches'][0]['path']='src/not_the_partition.rs'
        if defect=='range':d['patches'][0]['changes'][0][0]=0
        if defect=='post':d['patches'][0]['post']='0'*64
        if defect=='test_pin':d['test']['sha256']='0'*64
        fs.put(mat/'source-patches.json','file',json.dumps(d).encode())
        fs.put(mat/'scratch_reuse_tests.rs.in','file',testbytes+(b'x' if defect=='test_bytes' else b''))
        stage=[]
        def index():
            allrows=dict(entries)
            for rel in stage:allrows[rel]=('100644',hobj('blob',(cand/rel).read_bytes()))
            return allrows
        def fakegit(g,label,src,*args):
            assert src==cand
            if args[0]=='add':
                assert args[1]=='--'
                for rel in args[2:]:
                    assert rel in run.PATCHED
                    if rel not in stage:stage.append(rel)
                return ''
            if args==('write-tree',):return treehash(index())
            if args==('diff','--name-only'):return ''
            if args==('diff','--cached','--name-only'):return '\n'.join(sorted(stage))
            if args==('rev-parse',run.TEST_TREE+':src'):return treehash({k[4:]:v for k,v in index().items() if k.startswith('src/')})
            raise AssertionError(args)
        class G:
            def check(self,live):assert live is False
        with patch.object(run,'git',fakegit):return run.candidate_prepare(G(),mat,cand)
    good=mock(None);assert good['production_tree']==run.PROD_TREE and good['test_bearing_tree']==run.TEST_TREE
    bad=['old','scope','range','post','test_pin','test_bytes']
    for defect in bad:
        try:mock(defect)
        except (guard.Stop,ValueError):pass
        else:raise AssertionError('patch mock accepted '+defect)
    return {'source_patch_mock_accepts':1,'source_patch_mock_refusals':len(bad),'source_patch_actual_write':False}

def read_inputs(base,mat):
    original={p:(base/p).read_bytes() for p in run.PATCHED[:-1]}
    entries={}
    for line in subprocess.check_output(['git','-C',str(base),'ls-tree','-r','-z','HEAD'],timeout=15).split(b'\0'):
        if line:
            info,path=line.split(b'\t',1);mode,kind,oid=info.split()
            assert kind in (b'blob',b'commit')
            entries[path.decode()]=(mode.decode(),oid.decode())
    return original,entries,(mat/'source-patches.json').read_text(),(mat/'scratch_reuse_tests.rs.in').read_bytes()

def exercise_lifecycle():
    class Root:
        def exists(self):return True
    with patch.object(guard,'physical_once',side_effect=[FileNotFoundError(),123]):
        assert guard.physical(Root(),True)==123
    for live,side in [(False,[FileNotFoundError()]),(True,[FileNotFoundError()]*3)]:
        with patch.object(guard,'physical_once',side_effect=side):
            try:guard.physical(Root(),live)
            except guard.Stop:pass
            else:raise AssertionError('unstable inventory accepted')
    class P:
        def __init__(self,done=False,term=True):self.done=done;self.term=term;self.group=not done;self.signals=[]
        def poll(self):return 0 if self.done else None
        def wait(self,timeout=None):
            if self.done:return 0
            raise subprocess.TimeoutExpired('mock',timeout)
        def kill(self,pid,sig):
            assert pid==42
            if sig==0:
                if not self.group:raise ProcessLookupError()
                return
            self.signals.append(sig)
            if sig==guard.signal.SIGTERM and self.term:self.done=True;self.group=False
            if sig==guard.signal.SIGKILL:self.done=True;self.group=False
    accepted=0
    for done,term,expected in [(True,True,[]),(False,True,[guard.signal.SIGTERM]),(False,False,[guard.signal.SIGTERM,guard.signal.SIGKILL])]:
        p=P(done,term)
        with patch.object(guard.os,'killpg',p.kill),patch.object(guard.time,'sleep',lambda *a:None):
            guard.quiesce(42,p);assert p.signals==expected and p.done and not p.group
        accepted+=1
    p=P(True);p.group=True
    def stubborn(pid,sig):assert pid==42
    with patch.object(guard.os,'killpg',stubborn),patch.object(guard.time,'sleep',lambda *a:None):
        try:guard.quiesce(42,p)
        except guard.Stop as e:assert str(e)=='child_group_not_quiescent'
        else:raise AssertionError('lingering group accepted')
    return {'inventory_race_mock_accepts':1,'inventory_race_mock_refusals':2,'quiescence_mock_accepts':accepted,'quiescence_mock_refusals':1,'actual_process_signaled':False}

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--baseline',type=Path,required=True);p.add_argument('--materials',type=Path,required=True);a=p.parse_args()
    print(json.dumps({**exercise(),**exercise_patch(*read_inputs(a.baseline,a.materials)),**exercise_lifecycle()},sort_keys=True))
