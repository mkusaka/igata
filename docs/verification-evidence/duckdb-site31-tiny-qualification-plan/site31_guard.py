#!/usr/bin/env python3
"""Additional stricter tiny-only guard around unchanged historical guarded stages."""
import json,os,shutil,stat,time
from pathlib import Path
FREE=20*1024**3
RAM=4*1024**3
OWNED=2*1024**3
COMPILER=256*1024**2
TINY=128*1024**2
SECONDS=20*60
def require(ok,reason):
    if not ok:raise RuntimeError(reason)
def counters():
    root=Path('/sys/fs/cgroup').resolve(strict=True)
    rows=[x[3:] for x in Path('/proc/self/cgroup').read_text().splitlines() if x.startswith('0::')]
    require(len(rows)==1,'cgroup_membership')
    cg=(root/rows[0].lstrip('/')).resolve(strict=True);require(cg.is_relative_to(root),'cgroup_path')
    st=cg.stat();events={k:int(v) for k,v in (x.split() for x in (cg/'memory.events').read_text().splitlines())}
    keys={'oom','oom_kill'}|({'oom_group_kill'} if 'oom_group_kill' in events else set())
    require(keys<=set(events) and all(events[k]>=0 for k in keys),'cgroup_events')
    host=[int(x.split()[1])*1024 for x in Path('/proc/meminfo').read_text().splitlines() if x.startswith('MemAvailable:')]
    oom=[int(x.split()[1]) for x in Path('/proc/vmstat').read_text().splitlines() if x.startswith('oom_kill ')]
    require(len(host)==len(oom)==1 and host[0]>=0 and oom[0]>=0,'system_resources')
    cur=int((cg/'memory.current').read_text().strip());maxv=(cg/'memory.max').read_text().strip()
    require(cur>=0 and (maxv=='max' or maxv.isdecimal()),'cgroup_memory')
    available=min(host[0],int(maxv)-cur) if maxv!='max' else host[0]
    return {'oom':{'dev':st.st_dev,'ino':st.st_ino,'events':{k:events[k] for k in sorted(keys)},'system':oom[0]},'ram':available}
def allocated(paths):
    # Bounded retry only for a live disappearing owned file. No symlink traversal.
    for attempt in range(3):
        size=0
        try:
            for root in paths:
                try:st=root.lstat()
                except FileNotFoundError:continue
                require(stat.S_ISDIR(st.st_mode) and not root.is_symlink(),'owned_root')
                size+=st.st_blocks*512
                for base,dirs,files in os.walk(root,followlinks=False,onerror=lambda e:(_ for _ in ()).throw(e)):
                    for name in dirs+files:
                        st=(Path(base)/name).lstat()
                        size+=st.st_blocks*512
            return size
        except FileNotFoundError:
            if attempt==2:raise
    raise RuntimeError('owned_inventory')
def setup_devices():
    # The system apt stage and its default transient paths must be on the
    # same filesystem as the owned job roots. Otherwise refuse this scope.
    return {Path(n).stat().st_dev for n in ('/','/usr','/var/cache/apt','/var/lib/apt','/var/lib/dpkg','/tmp')}
def initialize(root):
    require(root.is_dir() and not root.is_symlink() and root.resolve()==root and not any(root.iterdir()),'fresh_owned_root')
    c=counters();free=shutil.disk_usage(root).free
    require(free>=FREE and c['ram']>=RAM,'initial_resource')
    return {'schema':1,'start_monotonic':time.monotonic(),'free':free,'oom':c['oom']}
class Guard:
    def __init__(self,root,source,baseline):
        self.root=root;self.source=source;self.control=source.parent/'control';self.base=baseline;self.mins={'free':10**30,'ram':10**30}
        self.peaks={'owned':0,'growth':0}
        require(type(baseline) is dict and baseline.get('schema')==1 and
                type(baseline.get('start_monotonic')) in (int,float) and type(baseline.get('free')) is int
                and baseline['free']>=FREE and type(baseline.get('oom')) is dict,'baseline_schema')
        dev=root.stat().st_dev
        require(source.stat().st_dev==self.control.stat().st_dev==dev and setup_devices()=={dev},'same_owned_filesystem')
        self.sample()
    def remaining(self):
        elapsed=time.monotonic()-self.base['start_monotonic']
        require(elapsed>=0,'monotonic_baseline')
        return SECONDS-elapsed
    def sample(self):
        c=counters();free=shutil.disk_usage(self.root).free
        require(shutil.disk_usage(self.source).free>=FREE,'source_free')
        owned=allocated((self.root,self.source,self.control));growth=max(0,self.base['free']-free)
        require(self.remaining()>0 and c['oom']==self.base['oom'] and free>=FREE and c['ram']>=RAM and owned<=OWNED and growth<=OWNED,'strict_global_guard')
        self.mins['free']=min(self.mins['free'],free);self.mins['ram']=min(self.mins['ram'],c['ram'])
        self.peaks['owned']=max(self.peaks['owned'],owned);self.peaks['growth']=max(self.peaks['growth'],growth)
    def attach(self,m):
        original_mem=m.memory;original_guarded=m.guarded
        def memory():
            self.sample()
            return original_mem()
        def guarded(command,cwd,env,logs,name,watch,budget=720,cap=None):
            self.sample()
            wanted=COMPILER if name=='compiler-build' else TINY
            expected_budget=600 if name=='compiler-build' else 240
            remain=self.remaining();require(remain>1,'whole_deadline')
            row=original_guarded(command,cwd,env,logs,name,watch,
                budget=min(budget,expected_budget,remain-1),cap=min(cap if cap is not None else m.CAP,wanted))
            self.sample()
            require(row['reason'] is None or row['status']=='unaccepted','guarded_status')
            return row
        m.memory=memory;m.guarded=guarded
        return m
    def receipt(self):
        self.sample()
        return {'minimum_free':self.mins['free'],'minimum_ram':self.mins['ram'],
                'peak_owned':self.peaks['owned'],'peak_growth':self.peaks['growth'],
                'oom_initial':self.base['oom'],'oom_final':counters()['oom'],'whole_deadline_seconds':SECONDS,
                'compiler_cap':COMPILER,'tiny_target_cap':TINY}
