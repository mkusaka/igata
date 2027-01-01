#!/usr/bin/env python3
"""Bounded isolated standard-hosted benign mock-host observation."""
import hashlib, os, shutil, signal, stat, subprocess, time
from pathlib import Path
MIN_FREE=10*1024**3
MIN_RAM=4*1024**3
MAX_GROWTH=1024**3
MAX_TARGET=256*1024**2
MAX_LOG=256*1024
def available_memory():
    for line in Path('/proc/meminfo').read_text().splitlines():
        if line.startswith('MemAvailable:'):return int(line.split()[1])*1024
    raise RuntimeError('MemAvailable unavailable')
def cgroup_headroom():
    v2=[line.split(':',2)[2] for line in Path('/proc/self/cgroup').read_text().splitlines() if line.startswith('0::')]
    if len(v2)!=1 or not v2[0].startswith('/'):raise RuntimeError('cgroup-v2-required')
    root=Path('/sys/fs/cgroup').resolve(strict=True)
    group=(root/v2[0].lstrip('/')).resolve(strict=True)
    if not group.is_relative_to(root):raise RuntimeError('cgroup-identity')
    limits=[]
    for ancestor in (group,*group.parents):
        if not ancestor.is_relative_to(root):break
        limit_path=ancestor/'memory.max';used_path=ancestor/'memory.current'
        if ancestor==root and not limit_path.exists() and not used_path.exists():continue
        limit=limit_path.read_text().strip()
        used=int(used_path.read_text())
        if limit!='max':limits.append(max(0,int(limit)-used))
    return min(limits) if limits else None

OOM_KEYS=('cgroup_oom','cgroup_oom_kill','system_oom_kill','oom_cgroup_dev','oom_cgroup_inode')
def selected_counters(path, keys):
    found={}
    for line in path.read_text().splitlines():
        columns=line.split()
        if columns and columns[0] in keys:
            if len(columns)!=2 or columns[0] in found or not columns[1].isdigit():
                raise ValueError('invalid or duplicate OOM counter')
            found[columns[0]]=int(columns[1])
    if set(found)!=set(keys):
        raise ValueError('required OOM counter unavailable')
    return found
def oom_observation(proc_cgroup=Path('/proc/self/cgroup'), cgroup_root=Path('/sys/fs/cgroup'), vmstat=Path('/proc/vmstat')):
    # The actual compiler/child process groups inherit this runner's v2 memory cgroup.
    # Also require the system-wide Linux OOM-kill count. No path or raw event data is logged.
    try:
        v2=[line.split(':',2)[2] for line in proc_cgroup.read_text().splitlines() if line.startswith('0::')]
        if len(v2)!=1 or not v2[0].startswith('/'):
            raise ValueError('unique v2 memory cgroup unavailable')
        root=cgroup_root.resolve(strict=True);group=(root/v2[0].lstrip('/')).resolve(strict=True)
        if not group.is_relative_to(root):
            raise ValueError('cgroup path outside mounted v2 hierarchy')
        identity=group.stat()
        local=selected_counters(group/'memory.events',('oom','oom_kill'))
        system=selected_counters(vmstat,('oom_kill',))
        # Detect a cgroup move or replacement during the observation itself.
        later=group.stat()
        if (identity.st_dev,identity.st_ino)!=(later.st_dev,later.st_ino) or v2!=[line.split(':',2)[2] for line in proc_cgroup.read_text().splitlines() if line.startswith('0::')]:
            raise ValueError('memory cgroup identity changed during observation')
        return {'cgroup_oom':local['oom'],'cgroup_oom_kill':local['oom_kill'],'system_oom_kill':system['oom_kill'],'oom_cgroup_dev':identity.st_dev,'oom_cgroup_inode':identity.st_ino}
    except (OSError,ValueError,RuntimeError):
        return {key:None for key in OOM_KEYS}
def oom_unchanged(initial,obs):
    return all(type(initial.get(k)) is int and initial[k]>=0 and type(obs.get(k)) is int and obs[k]==initial[k] for k in OOM_KEYS)


def digest(data):return hashlib.sha256(data).hexdigest()
class Stop(Exception):pass
def _raise(err):
    raise err
def tree_bytes(root):
    # Guard only the job's freshly owned tree. Never traverse symlink dirs.
    # Conservative logical-or-allocated bytes, de-duplicated by device/inode.
    try:
        top=root.lstat()
    except FileNotFoundError:
        return 0
    if not stat.S_ISDIR(top.st_mode) or root.resolve()!=root.absolute():
        raise Stop('unexpected_owned_root_type')
    for attempt in range(3):
        try:
            seen=set()
            total=0
            def add(p):
                nonlocal total
                s=p.lstat()
                if not (stat.S_ISDIR(s.st_mode) or stat.S_ISREG(s.st_mode) or stat.S_ISLNK(s.st_mode)):
                    raise Stop('unexpected_owned_file_type')
                ident=(s.st_dev,s.st_ino)
                if ident not in seen:
                    seen.add(ident)
                    total+=max(s.st_size,s.st_blocks*512)
            add(root)
            for directory,dirs,files in os.walk(root,followlinks=False,onerror=_raise):
                for name in dirs+files:
                    add(Path(directory)/name)
            return total
        except FileNotFoundError:
            if attempt==2:
                raise Stop('owned_tree_unstable')
    raise Stop('owned_tree_unstable')

class Guard:
    def __init__(self,owned):
        self.owned=owned
        self.targets={k:owned/('target-'+k) for k in ('compiler','guest')}
        self.initial=self.observe()
        self.deadline=time.monotonic()+13*60
        self.minimum_free=self.initial['free']
        self.minimum_ram=self.initial['ram']
        self.peak_growth=0
        self.peak_owned=0
        self.target_peaks={k:0 for k in self.targets}
        self.last=None
        self.check()
    def observe(self):
        disk=shutil.disk_usage(self.owned)
        return {'free':disk.free,'used':disk.used,'ram':available_memory(),'headroom':cgroup_headroom(),
                'owned':tree_bytes(self.owned),'targets':{k:tree_bytes(p) for k,p in self.targets.items()},**oom_observation()}
    def check(self):
        obs=self.observe()
        if set(obs['targets'])!=set(self.targets) or any(type(n) is not int or n<0 for n in (obs['owned'],*obs['targets'].values())):
            raise Stop('owned_measurement')
        self.minimum_free=min(self.minimum_free,obs['free'])
        self.minimum_ram=min(self.minimum_ram,obs['ram'])
        self.peak_growth=max(self.peak_growth,obs['used']-self.initial['used'])
        self.peak_owned=max(self.peak_owned,obs['owned'])
        for k,v in obs['targets'].items():
            self.target_peaks[k]=max(self.target_peaks[k],v)
        if (obs['free']<MIN_FREE or obs['ram']<MIN_RAM or self.peak_growth>MAX_GROWTH or
            self.peak_owned>MAX_GROWTH or any(x>MAX_TARGET for x in self.target_peaks.values()) or
            (obs['headroom'] is not None and obs['headroom']<MIN_RAM) or
            not oom_unchanged(self.initial,obs) or time.monotonic()>=self.deadline):
            raise Stop('resource_or_deadline')
        return obs
    def snapshot(self):
        obs=self.check()
        return {'minimum_free':self.minimum_free,'minimum_ram':self.minimum_ram,'peak_growth':self.peak_growth,
                'peak_owned':self.peak_owned,'target_peaks':self.target_peaks,
                'oom_initial':{k:self.initial[k] for k in OOM_KEYS},'oom_final':{k:obs[k] for k in OOM_KEYS}}
    def child(self,name,argv,cwd,env,timeout):
        if not name.replace('-','').isalnum():
            raise Stop('child_name')
        self.last={'stage':name,'guard_clear':False}
        self.check()
        start=time.monotonic()
        p=None
        raw=self.owned/'raw'
        out=raw/(name+'.stdout')
        err=raw/(name+'.stderr')
        def sizes():
            return sum(p.stat().st_size for p in (out,err) if p.exists())
        try:
            with out.open('xb') as a,err.open('xb') as b:
                p=subprocess.Popen([str(x) for x in argv],cwd=cwd,env=env,stdout=a,stderr=b,start_new_session=True)
                while p.poll() is None:
                    self.check()
                    if time.monotonic()-start>=timeout or sizes()>MAX_LOG:
                        raise Stop('child_time_or_log')
                    time.sleep(.25)
                code=p.wait()
            self.check()
            if sizes()>MAX_LOG:
                raise Stop('child_log_limit')
            # A returned parent whose newly-created group still exists is
            # not a qualified child. Stop rather than killing an uncertain group.
            try:
                os.killpg(p.pid,0)
            except ProcessLookupError:
                pass
            else:
                raise Stop('child_group_not_quiescent')
            a=out.read_bytes();b=err.read_bytes()
            self.last={'stage':name,'guard_clear':True,'exit':code,'stdout_bytes':len(a),'stderr_bytes':len(b),
                       'stdout_sha256':digest(a),'stderr_sha256':digest(b)}
            return code,a,b
        finally:
            if p is not None and p.poll() is None:
                for sig in (signal.SIGTERM,signal.SIGKILL):
                    try:
                        os.killpg(p.pid,sig)
                    except ProcessLookupError:
                        pass
                    try:
                        p.wait(timeout=3)
                        break
                    except subprocess.TimeoutExpired:
                        pass
                if p.poll() is None:
                    raise Stop('child_cleanup')

def self_test():
    base={'free':MIN_FREE+1,'used':100,'ram':MIN_RAM+1,'headroom':None,'owned':1,
          'targets':{'compiler':1,'guest':1},**{k:0 for k in OOM_KEYS}}
    def fake(obs,expired=False):
        g=Guard.__new__(Guard)
        g.targets={'compiler':None,'guest':None}
        g.initial=base.copy()
        g.minimum_free=base['free'];g.minimum_ram=base['ram']
        g.peak_growth=0;g.peak_owned=0;g.target_peaks={k:0 for k in g.targets}
        g.deadline=time.monotonic()+(-1 if expired else 30)
        g.observe=lambda:obs
        return g
    assert fake(base).check()==base
    failures=0
    for obs in (
        {**base,'free':MIN_FREE-1},{**base,'ram':MIN_RAM-1},{**base,'headroom':MIN_RAM-1},
        {**base,'used':100+MAX_GROWTH+1},{**base,'owned':MAX_GROWTH+1},
        {**base,'targets':{'compiler':MAX_TARGET+1,'guest':1}},
        {**base,'targets':{'compiler':1,'guest':MAX_TARGET+1}},
        {**base,'targets':{'compiler':1}},
        {**base,'cgroup_oom':1},{**base,'cgroup_oom_kill':1},{**base,'system_oom_kill':1},
        {**base,'oom_cgroup_inode':1},{**base,'cgroup_oom':None},
    ):
        try:
            fake(obs).check()
        except Stop:
            failures+=1
        else:
            raise AssertionError('guard_adverse_control_accepted')
    try:
        fake(base,True).check()
    except Stop:
        failures+=1
    else:
        raise AssertionError('deadline_adverse_control_accepted')
    return {'guard_accepts':1,'guard_refusals':failures}
