"""Bounded isolated scratch-reuse experiment guard; no publication of private raw logs."""
import hashlib, json, os, re, shutil, signal, stat, subprocess, time
from pathlib import Path
G=1<<30
M=1<<20
MIN_FREE=10*G
MIN_RAM=4*G
MAX_CHARGE=3*G
MAX_LOG=4*M
class Stop(RuntimeError):pass

def need(ok,reason):
    if not ok:raise Stop(reason)
def sha(b):return hashlib.sha256(b).hexdigest()
def filehash(p):
    st=p.lstat();need(stat.S_ISREG(st.st_mode) and st.st_nlink==1,'file_type')
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def physical_once(root):
    seen=set();size=0
    def onerror(e):raise e
    for here,dirs,files in os.walk(root,followlinks=False,onerror=onerror):
        for p in [Path(here),*(Path(here)/x for x in dirs),*(Path(here)/x for x in files)]:
            s=p.lstat();k=(s.st_dev,s.st_ino)
            if k not in seen:seen.add(k);size+=s.st_blocks*512
    return size
def physical(root,live=False):
    if not root.exists():return 0
    for i in range(3 if live else 1):
        try:return physical_once(root)
        except FileNotFoundError:
            if not live or i==2:raise Stop('unstable_physical_inventory') from None
    raise Stop('unstable_physical_inventory')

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


def cgroup():
    obs=oom_observation()
    need(all(type(obs.get(k)) is int and obs[k]>=0 for k in OOM_KEYS),'oom_observation')
    return tuple(obs[k] for k in OOM_KEYS),cgroup_headroom()

def enforce(used,free,ram,events_same,elapsed,targets):
    need(used<=MAX_CHARGE,'scratch_limit')
    need(free>=MIN_FREE,'disk_floor')
    need(ram>=MIN_RAM,'ram_floor')
    need(events_same,'oom_change')
    need(elapsed<28*60,'job_deadline')
    for size,cap in targets:need(size<=cap,'target_limit')
def group_alive(pid):
    try:os.killpg(pid,0);return True
    except ProcessLookupError:return False
def quiesce(pid,p):
    # Only process group created with start_new_session by this guard.
    if p.poll() is None:
        try:os.killpg(pid,signal.SIGTERM)
        except ProcessLookupError:pass
        try:p.wait(timeout=3)
        except subprocess.TimeoutExpired:pass
    if group_alive(pid):
        try:os.killpg(pid,signal.SIGKILL)
        except ProcessLookupError:pass
    try:p.wait(timeout=5)
    except subprocess.TimeoutExpired:raise Stop('child_cleanup') from None
    for _ in range(20):
        if not group_alive(pid):return
        time.sleep(.05)
    raise Stop('child_group_not_quiescent')
class Guard:
    def __init__(self,owned,base,candidate,mat,evidence,targets):
        self.owned=owned;self.volumes=(owned,base,candidate,mat,evidence);self.targets=targets
        self.start=time.monotonic();self.events,_=cgroup();self.events_last=self.events
        self.initial_fs={p.stat().st_dev:shutil.disk_usage(p).used for p in self.volumes}
        self.minimum_disk=None;self.minimum_ram=None;self.peak=0;self.peak_fs_growth=0;self.target_peaks={k:0 for k in targets}
        self.logdir=owned/'private-logs';self.logdir.mkdir();self.records={};self.stage='preflight'
        self.check(False)
    def check(self,live):
        size=physical(self.owned,live)
        disks={p.stat().st_dev:shutil.disk_usage(p) for p in self.volumes}
        need(set(disks)==set(self.initial_fs),'volume_identity')
        growth=sum(max(0,x.used-self.initial_fs[k]) for k,x in disks.items())
        disk=min(x.free for x in disks.values())
        ram=1024*int(next(x.split()[1] for x in Path('/proc/meminfo').read_text().splitlines() if x.startswith('MemAvailable:')))
        events,headroom=cgroup();self.events_last=events
        if headroom is not None:ram=min(ram,headroom)
        self.peak=max(self.peak,size);self.peak_fs_growth=max(self.peak_fs_growth,growth)
        self.minimum_disk=disk if self.minimum_disk is None else min(disk,self.minimum_disk)
        self.minimum_ram=ram if self.minimum_ram is None else min(ram,self.minimum_ram)
        values=[]
        for k,(path,cap) in self.targets.items():
            a=physical(path,live);self.target_peaks[k]=max(self.target_peaks[k],a);values.append((a,cap))
        enforce(max(size,growth),disk,ram,self.events==events,time.monotonic()-self.start,values)
    def child(self,label,argv,env,cwd,timeout):
        self.stage=label;need(re.fullmatch(r'[A-Za-z0-9_-]{1,80}',label) and label not in self.records,'stage_identity')
        self.check(False)
        stdout=self.logdir/(label+'.stdout');stderr=self.logdir/(label+'.stderr')
        p=None;code=None;guard=None;start=time.monotonic()
        try:
            with stdout.open('xb') as out,stderr.open('xb') as err:
                p=subprocess.Popen([str(x) for x in argv],cwd=cwd,env=env,stdin=subprocess.DEVNULL,stdout=out,stderr=err,start_new_session=True)
                try:
                    while p.poll() is None:
                        self.check(True);need(time.monotonic()-start<=timeout,'stage_timeout')
                        need(stdout.stat().st_size<=MAX_LOG and stderr.stat().st_size<=MAX_LOG,'stage_log_limit')
                        time.sleep(.25)
                    code=p.wait()
                    if group_alive(p.pid):
                        quiesce(p.pid,p);raise Stop('unexpected_child_descendants')
                    self.check(False)
                    need(stdout.stat().st_size<=MAX_LOG and stderr.stat().st_size<=MAX_LOG,'stage_log_limit')
                finally:
                    if p.poll() is None or group_alive(p.pid):quiesce(p.pid,p)
        except Stop as e:
            guard=str(e) if len(e.args)==1 and re.fullmatch(r'[a-z0-9_]+',str(e)) else 'unknown_guard'
        except (OSError,ValueError,subprocess.SubprocessError):
            guard='child_observation_failed'
        finally:
            if stdout.is_file() and stderr.is_file():
                rec={'stage':label,'exit':code,'guard':guard,'stdout_bytes':stdout.stat().st_size,'stderr_bytes':stderr.stat().st_size,
                     'stdout_sha256':filehash(stdout),'stderr_sha256':filehash(stderr)}
                self.records[label]=rec
                print('SCRATCH_STAGE '+json.dumps(rec,sort_keys=True),flush=True)
        if guard is not None:raise Stop(guard)
        return {'exit':code,'guard':None,'stdout':stdout.read_bytes(),'stderr':stderr.read_bytes()}
    def final(self):
        self.check(False)
        return {'peak_owned_bytes':self.peak,'peak_filesystem_growth_bytes':self.peak_fs_growth,
                'minimum_free_bytes':self.minimum_disk,'minimum_ram_bytes':self.minimum_ram,
                'target_peak_bytes':self.target_peaks,'oom_initial':list(self.events),'oom_final':list(self.events_last)}
