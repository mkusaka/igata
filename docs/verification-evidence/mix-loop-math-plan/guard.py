#!/usr/bin/env python3
"""Bounded standard-hosted mathematical verification only."""
import hashlib, os, shutil, signal, subprocess, time
from pathlib import Path
MIN_FREE=10*1024**3
MIN_RAM=4*1024**3
MAX_GROWTH=3*1024**3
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
class Guard:
    def __init__(self,scratch):
        self.scratch=scratch;self.initial=self.observe();self.deadline=time.monotonic()+17*60
        self.minimum_free=self.initial['free'];self.minimum_ram=self.initial['ram'];self.peak_growth=0;self.last=None
        self.check()
    def observe(self):
        disk=shutil.disk_usage(self.scratch)
        return {'free':disk.free,'used':disk.used,'ram':available_memory(),'headroom':cgroup_headroom(),**oom_observation()}
    def check(self):
        obs=self.observe()
        self.minimum_free=min(self.minimum_free,obs['free']);self.minimum_ram=min(self.minimum_ram,obs['ram'])
        self.peak_growth=max(self.peak_growth,obs['used']-self.initial['used'])
        if obs['free']<MIN_FREE or obs['ram']<MIN_RAM or self.peak_growth>MAX_GROWTH or (obs['headroom'] is not None and obs['headroom']<MIN_RAM) or not oom_unchanged(self.initial,obs) or time.monotonic()>=self.deadline:
            raise Stop('resource_or_deadline')
        return obs
    def snapshot(self):
        obs=self.check()
        return {'minimum_free':self.minimum_free,'minimum_ram':self.minimum_ram,'peak_growth':self.peak_growth,'oom_initial':{k:self.initial[k] for k in OOM_KEYS},'oom_final':{k:obs[k] for k in OOM_KEYS}}
    def child(self,name,argv,cwd,env,timeout):
        self.last={'stage':name,'guard_clear':False};self.check();start=time.monotonic();p=None;raw=self.scratch/(name+'.raw')
        try:
            with raw.open('xb') as f:
                p=subprocess.Popen(argv,cwd=cwd,env=env,stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
                while p.poll() is None:
                    self.check()
                    if time.monotonic()-start>=timeout or raw.stat().st_size>MAX_LOG:raise Stop('child_time_or_log')
                    time.sleep(.25)
                code=p.wait()
            self.check()
            if raw.stat().st_size>MAX_LOG:raise Stop('child_log_limit')
            data=raw.read_bytes();self.last={'stage':name,'guard_clear':True,'exit':code,'raw_bytes':len(data),'raw_sha256':digest(data)}
            return code,data
        finally:
            if p is not None and p.poll() is None:
                for sig in (signal.SIGTERM,signal.SIGKILL):
                    try:os.killpg(p.pid,sig)
                    except ProcessLookupError:pass
                    try:p.wait(timeout=3);break
                    except subprocess.TimeoutExpired:pass
                if p.poll() is None:raise Stop('child_cleanup')
            if self.last and not self.last['guard_clear']:
                self.last['exit']=p.poll() if p is not None else None
                if raw.is_file():
                    self.last['raw_bytes']=raw.stat().st_size
                    if raw.stat().st_size<=MAX_LOG:self.last['raw_sha256']=digest(raw.read_bytes())
