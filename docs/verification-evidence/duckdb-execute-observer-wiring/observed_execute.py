"""Inert observer wiring for the exact historical execute-only harness.

No compiler, guest or oracle edits. The original harness execute/run and
successful_test remain executable authority. Only observe its precise child.
"""
from __future__ import annotations
import argparse, hashlib, importlib.util, json, os, pathlib, stat, struct, subprocess, sys
from observe import observe, CASES
SOURCE_SHA='d0d2d54f0ea7bba941eb636bcd7596fde2ece7b5009de8730eb795bf930c04f1'
PROFILES={'tiny':('duckdb-constructor-host-tests','generated_guest_calls_only_known_constructor_hooks',8,4),
          'official':('duckdb-constructors','constructors_match_the_official_worker',7,258)}
EVENTS=('preflight','attempted','spawned','spawn_error','returned','wrapper')


def require(ok,reason):
    if not ok:raise ValueError(reason)


def sha(path):
    h=hashlib.sha256()
    with path.open('rb') as f:
        for b in iter(lambda:f.read(1024*1024),b''):h.update(b)
    return h.hexdigest()


def put(path,data):
    # A missing record after cancellation means not observed, never success.
    raw=(json.dumps(data,separators=(',',':'),sort_keys=True)+'\n').encode()
    require(len(raw)<=4096,'bounded event exceeded')
    with path.open('xb') as f:
        f.write(raw);f.flush();os.fsync(f.fileno())


def read(path):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size<=4096,'missing or invalid bounded event')
    return json.loads(path.read_text())


def elf_x64(path):
    with path.open('rb') as f:b=f.read(64)
    return len(b)==64 and b[:7]==b'\x7fELF\x02\x01\x01' and struct.unpack_from('<HHI',b,16) in ((2,62,1),(3,62,1))


def preflight(work,profile_receipt,profile,events):
    facts=dict(build_verified=False,binary_identity='unknown',binary_sha256=None,binary_bytes=None,format_verified=None)
    binary=None
    try:
        require(profile in PROFILES,'unknown profile')
        br=work/'diagnostics/build.json'; prev=json.loads(br.read_text()); pr=json.loads(profile_receipt.read_text())
        wanted={'igata-guest','igata-support'}|{f'igata-group{i}' for i in range(PROFILES[profile][3]-2)}
        require(prev['exit']==0 and set(pr['libraries'])==wanted and len(pr['libraries'])==len(wanted) and pr['build_finished'] is True and pr['test_artifacts']==1 and str(pr['profile']['opt_level'])=='s','unadmitted actual build profile')
        require(pr['test_binary_sha256']==prev['test_binary_sha256'],'mismatched build/profile digest')
        facts['build_verified']=True
        selected=work/prev['test_executable']; facts['binary_identity']='missing'
        require(selected.is_file() and not selected.is_symlink(),'selected executable missing or linked')
        binary=selected.resolve(strict=True); facts['binary_identity']='changed'
        require(binary.is_relative_to((work/'target').resolve()) and stat.S_ISREG(binary.stat().st_mode),'selected executable outside target')
        facts.update(binary_sha256=sha(binary),binary_bytes=binary.stat().st_size)
        require(facts['binary_sha256']==pr['test_binary_sha256'] and facts['binary_bytes']==pr['test_binary_bytes'],'selected binary identity changed')
        facts['format_verified']=elf_x64(binary)
        if not facts['format_verified']:facts['binary_identity']='wrong_format';raise ValueError('unaccepted ELF format')
        facts['binary_identity']='verified'
        facts.update(profile_receipt_sha256=sha(profile_receipt),build_receipt_sha256=sha(br))
    except (OSError,ValueError,KeyError,TypeError):
        binary=None
    put(events/'preflight.json',facts)
    return binary


class Recorder:
    def __init__(self,events):self.events=events;self.failed=False
    def before(self,name,data):put(self.events/(name+'.json'),data)
    def after(self,name,data):
        # A recording failure after successful spawn must not abandon the child.
        # Let the original harness finish/wait (or its original outer guard stop it).
        try:self.before(name,data)
        except (OSError,ValueError):self.failed=True


class Child:
    def __init__(self,proc,rec):self.proc=proc;self.rec=rec;self.recorded=False
    def mark(self,value):
        if value is not None and not self.recorded:
            self.recorded=True;self.rec.after('returned',{'returncode':value})
        return value
    def poll(self):return self.mark(self.proc.poll())
    def wait(self,*a,**k):return self.mark(self.proc.wait(*a,**k))
    @property
    def returncode(self):return self.mark(self.proc.returncode)


class SubprocessProxy:
    # Module-local proxy only, never mutates subprocess globally.
    def __init__(self,real,rec,binary,work):self.real=real;self.rec=rec;self.binary=binary;self.work=work;self.used=False
    def __getattr__(self,name):return getattr(self.real,name)
    def Popen(self,command,*a,**k):
        require(not self.used and command==[str(self.binary),'--test-threads=1','--nocapture'] and k.get('cwd')==self.work/'guest' and not a,'unexpected execution command')
        self.used=True;self.rec.before('attempted',{'attempted':True})
        try:proc=self.real.Popen(command,*a,**k)
        except OSError as exc:
            category=('missing_file' if isinstance(exc,FileNotFoundError) else 'permission' if isinstance(exc,PermissionError) else 'exec_format' if exc.errno==8 else 'other_spawn_error')
            self.rec.after('spawn_error',{'category':category});raise
        child=Child(proc,self.rec);self.rec.after('spawned',{'spawned':True});return child


def load_source(path):
    require(path.is_file() and not path.is_symlink() and sha(path)==SOURCE_SHA,'wrong exact historical execute source')
    spec=importlib.util.spec_from_file_location('exact_original_execute',path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m


def run_observed(source,work,profile_receipt,profile,events):
    events.mkdir(exist_ok=False);rec=Recorder(events)
    binary=preflight(work,profile_receipt,profile,events)
    code=1
    try:
        require(binary is not None,'prelaunch identity rejected')
        m=load_source(source);m.subprocess=SubprocessProxy(m.subprocess,rec,binary,work)
        name,case,count,_=PROFILES[profile]
        args=argparse.Namespace(test_name=name,required_case=case,min_passed=count,stage='execute')
        # This is exactly the original selected execute path; original receipt,
        # command, cwd, env, wait, strict required case and min count untouched.
        try:code=m.execute(args,work,work/'diagnostics')
        except (OSError,RuntimeError,ValueError,KeyError) as exc:
            # Same original error/exit behavior, preserve its raw error receipt.
            m.receipt(work/'diagnostics','execute',{'exit':1,'error':str(exc)});code=1
    except (OSError,RuntimeError,ValueError,KeyError):code=1
    if rec.failed:code=1
    rec.after('wrapper',{'exit':code,'observation_complete':not rec.failed})
    return 1 if rec.failed else code


def final_observation(profile,events,log,stage,oracle_verified):
    facts=dict(build_verified=None,binary_identity='unknown',binary_sha256=None,binary_bytes=None,format_verified=None,launch_attempted=None,launch_error=None,child_exit=None,child_signal=None,guard='unknown',wrapper_exit=None,oracle_verified=oracle_verified)
    raw=None;extra={};inconsistent=False
    try:
        require(profile in PROFILES,'unknown profile')
        if events.exists():
            require(events.is_dir() and not events.is_symlink(),'invalid events path')
            require(all(x.name in {n+'.json' for n in EVENTS} for x in events.iterdir()),'unregistered event')
        def optional(n):
            p=events/(n+'.json');return read(p) if p.exists() else None
        pre=optional('preflight');att=optional('attempted');spawn=optional('spawned');error=optional('spawn_error');ret=optional('returned');wrapper=optional('wrapper')
        if pre:
            keys=('build_verified','binary_identity','binary_sha256','binary_bytes','format_verified')
            require(set(pre) in (set(keys),set(keys)|{'profile_receipt_sha256','build_receipt_sha256'}),'unexpected preflight facts')
            facts.update({k:pre[k] for k in keys});extra={k:pre[k] for k in ('profile_receipt_sha256','build_receipt_sha256') if k in pre}
            require(all(isinstance(h,str) and len(h)==64 and all(c in '0123456789abcdef' for c in h) for h in extra.values()),'invalid receipt digest')
        if att is not None:require(att=={'attempted':True},'invalid attempted marker');facts['launch_attempted']=True
        elif pre is not None:facts['launch_attempted']=False
        if spawn is not None:require(att is not None and spawn=={'spawned':True} and error is None,'invalid spawned marker')
        if error is not None:require(att is not None and spawn is None and ret is None and set(error)=={'category'},'invalid error marker');facts['launch_error']=error['category']
        if ret is not None:
            require(spawn is not None and set(ret)=={'returncode'} and type(ret['returncode']) is int,'invalid returned marker')
            k=ret['returncode'];facts['child_exit']=k if k>=0 else None;facts['child_signal']=-k if k<0 else None
        if stage is not None:
            why=stage.get('reason');facts['guard']='none' if why is None else 'timeout' if 'timeout' in why else 'oom' if 'OOM' in why else 'resource' if 'boundary' in why else 'observation'
        if wrapper is not None:
            require(set(wrapper)=={'exit','observation_complete'} and type(wrapper['exit']) is int and wrapper['exit'] in (0,1) and type(wrapper['observation_complete']) is bool,'invalid wrapper marker')
            facts['wrapper_exit']=wrapper['exit'];require(stage is None or stage.get('exit')==wrapper['exit'] or facts['guard']!='none','outer and inner wrapper exits disagree')
            if not wrapper['observation_complete']:facts['guard']='observation'
        if log.is_file() and not log.is_symlink():
            if log.stat().st_size<=1024*1024:raw=log.read_bytes()
            else:extra.update(raw_oversize_sha256=sha(log),raw_oversize_bytes=log.stat().st_size)
        result=observe(profile,facts,raw)
    except (OSError,RuntimeError,ValueError,KeyError,TypeError):
        # No untrusted exception text or malformed facts in the public compact event.
        inconsistent=True;extra={};result={'profile':profile,'classification':'observation_record_rejected','accepted':False}
    result.update(receipt_identities=extra,registered_event_invalid=inconsistent)
    require(len(json.dumps(result,separators=(',',':')).encode())<=4000,'compact observation exceeded');return result


def main():
    p=argparse.ArgumentParser();p.add_argument('--source-script',type=pathlib.Path,required=True);p.add_argument('--work',type=pathlib.Path,required=True);p.add_argument('--profile-receipt',type=pathlib.Path,required=True);p.add_argument('--profile',choices=PROFILES,required=True);p.add_argument('--events',type=pathlib.Path,required=True)
    a=p.parse_args();return run_observed(a.source_script,a.work.resolve(strict=True),a.profile_receipt,a.profile,a.events)
if __name__=='__main__':raise SystemExit(main())
