#!/usr/bin/env python3
"""One existing standard Hosted runner, exact inert source experiment, no publishing."""
import argparse, hashlib, json, os, re, shutil, signal, subprocess, sys, time
from pathlib import Path

MOLD_SHA='552ce17739dc46c89f092a37b61bd38caa98305d80b3abdd8a0fde6aef58b5cc'
MOLD_VERSION='mold 3.1.0 (8293c8b8f50c0fddb35cfb02ec1af445732841c0; compatible with GNU ld)'
RUST='rustc 1.101.0 (4fe83d837 2026-12-22)'
CARGO='cargo 1.101.0 (6b5fa4792 2026-12-16)'
LUA_URL='https://raw.githubusercontent.com/wapm-packages/lua/15bb0e8eff2f598cc2e066e9ea71ee1fcba7d1ca/lua.wasm'
LUA_SHA='9234df235b3a8dd74a28a3c0443dd18128037bed13e01bb6667736cb8e74ebf8'
LOCK_SHA='43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737'
MIN_FREE=10*1024**3
MIN_RAM=4*1024**3
MAX_FS_GROWTH=3*1024**3
MAX_TARGET=256*1024**2
MAX_ARTIFACT=25*1024**2

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def put(path,value):
    with path.open('x') as f:print(json.dumps(value,sort_keys=True,indent=2),file=f)
def command(args,cwd=None,env=None):return subprocess.check_output(args,cwd=cwd,env=env,text=True).strip()
def git(src,*args):return command(['git','-C',src,*args])
def sample_target_disk(root, *, live=False, allow_absent=False, check_guard=None, records=None, executor=None):
    """A live snapshot may race Cargo unlink; never accept partial du output."""
    if records is None:records=[]
    if executor is None:executor=subprocess.run
    if check_guard is not None:check_guard()
    if live and allow_absent:
        try:root.stat()
        except FileNotFoundError:
            records.append({'classification':'initial_target_not_yet_created','live':True});return 0,False
    attempts=3 if live else 1
    for attempt in range(1,attempts+1):
        if check_guard is not None:check_guard()
        try:
            completed=executor(['du','-sB1','--',root],stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                               env={**os.environ,'LC_ALL':'C'},timeout=8)
        except (OSError,subprocess.TimeoutExpired) as exc:
            records.append({'classification':'du_execution_error','live':live,'attempt':attempt,'error_type':type(exc).__name__})
            raise RuntimeError('target disk measurement execution failed') from exc
        if completed.returncode==0 and not completed.stderr:
            fields=completed.stdout.splitlines()
            columns=fields[0].split(maxsplit=1) if len(fields)==1 else []
            if len(columns)==2 and columns[0].isdigit():return int(columns[0]),True
            records.append({'classification':'du_malformed_success','live':live,'attempt':attempt,'stdout_sha256':hashlib.sha256(completed.stdout).hexdigest()})
            raise RuntimeError('malformed successful target disk measurement')
        lines=completed.stderr.decode(errors='replace').splitlines()
        enoent=(completed.returncode==1 and bool(lines) and all(line.startswith('du: cannot access ') and line.endswith(': No such file or directory') for line in lines))
        records.append({'classification':'transient_du_enoent' if live and enoent else 'du_error','live':live,'attempt':attempt,
                        'exit':completed.returncode,'stderr_sha256':hashlib.sha256(completed.stderr).hexdigest(),'stdout_sha256':hashlib.sha256(completed.stdout).hexdigest()})
        if not live or not enoent:raise RuntimeError('target disk measurement failed (non-retryable or stable sample)')
        if attempt==attempts:raise RuntimeError('target disk measurement exhausted three transient ENOENT attempts')
    raise RuntimeError('target disk measurement missing valid sample')

def disk_bytes(root):
    # Post-child stable sample: no absent-target allowance or transient retry.
    return sample_target_disk(root)[0]

def stop_own_child(child,signals):
    if child.poll() is not None:return child.wait()
    for name,sig in [('SIGINT',signal.SIGINT),('SIGTERM',signal.SIGTERM),('SIGKILL',signal.SIGKILL)]:
        try:os.killpg(child.pid,sig);signals.append(name)
        except ProcessLookupError:pass
        try:return child.wait(timeout=5)
        except subprocess.TimeoutExpired:pass
    raise RuntimeError('own child process group did not terminate after bounded cleanup')
def available_memory():
    for line in Path('/proc/meminfo').read_text().splitlines():
        if line.startswith('MemAvailable:'):return int(line.split()[1])*1024
    raise RuntimeError('MemAvailable unavailable')
def cgroup_headroom():
    try:
        limit=Path('/sys/fs/cgroup/memory.max').read_text().strip();used=int(Path('/sys/fs/cgroup/memory.current').read_text())
        return max(0,int(limit)-used) if limit!='max' else None
    except (OSError,ValueError):return None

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

class Runner:
    def __init__(self,scratch,out,paths):
        self.scratch=scratch;self.out=out;self.redactions=sorted({str(x) for x in paths if x},key=len,reverse=True)
        self.start=self.observe();self.steps=[];self.observations={};self.deadline=time.monotonic()+26*60
    def redact(self,value):
        text=str(value)
        for i,path in enumerate(self.redactions):text=text.replace(path,f'<runner-path-{i}>')
        return text
    def observe(self):
        disk=shutil.disk_usage(self.scratch);memory=available_memory();cgroup=cgroup_headroom()
        return {'fs_free':disk.free,'fs_used':disk.used,'mem_available':memory,'cgroup_headroom':cgroup,**oom_observation()}
    def allowed(self,obs):
        return oom_unchanged(self.start,obs) and obs['fs_free']>=MIN_FREE and obs['fs_used']-self.start['fs_used']<=MAX_FS_GROWTH and obs['mem_available']>=MIN_RAM and (obs['cgroup_headroom'] is None or obs['cgroup_headroom']>=MIN_RAM)
    def run(self,name,args,cwd=None,env=None,timeout=420,target_limit=None,expected_exit=0):
        before=self.observe();assert self.allowed(before),(name,'start guard',before)
        assert time.monotonic()<self.deadline,'experiment wall-clock budget exhausted'
        timeout=min(timeout,self.deadline-time.monotonic())
        raw=self.scratch/(name+'.raw.log');log=self.out/(name+'.log');start=time.monotonic();minimum=before.copy();peak_used=before['fs_used'];guard=None;max_target=0;last_target_check=0.0
        target_records=[];cleanup_signals=[];target_seen=False;target_final=None;child=None;status=None;after=None
        def observe_now():
            nonlocal peak_used,minimum
            obs=self.observe();peak_used=max(peak_used,obs['fs_used'])
            for k,v in obs.items():
                if v is not None:minimum[k]=v if minimum[k] is None else min(minimum[k],v)
            return obs
        def sampling_guard():
            obs=observe_now()
            if not self.allowed(obs) or time.monotonic()-start>timeout or raw.stat().st_size>MAX_ARTIFACT:
                raise RuntimeError('host resource/time/log guard during target resample')
        with raw.open('x') as f:
            try:
                child=subprocess.Popen(args,cwd=cwd,env=env,stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
                while child.poll() is None:
                    obs=observe_now();now=time.monotonic()
                    if not self.allowed(obs) or now-start>timeout or max_target>MAX_TARGET or raw.stat().st_size>MAX_ARTIFACT:
                        guard={'observation':obs,'time_limit':now-start>timeout,'target_disk_bytes_max':max_target,'raw_log_bytes':raw.stat().st_size};break
                    if target_limit is not None and now-last_target_check>=1:
                        measured,present=sample_target_disk(target_limit,live=True,allow_absent=not target_seen,check_guard=sampling_guard,records=target_records)
                        target_seen=target_seen or present;max_target=max(max_target,measured);last_target_check=now
                        if max_target>MAX_TARGET:
                            guard={'observation':observe_now(),'target_disk_bytes_max':max_target};break
                    time.sleep(0.4)
                status=stop_own_child(child,cleanup_signals) if guard is not None else child.wait()
            except Exception as exc:
                prior_guard=guard
                guard={'monitor_failure_type':type(exc).__name__,'monitor_failure':self.redact(str(exc))[:512]}
                if prior_guard is not None:guard['prior_guard']=prior_guard
            finally:
                if child is not None and child.poll() is None:
                    try:status=stop_own_child(child,cleanup_signals)
                    except Exception as exc:
                        if guard is None:guard={}
                        guard['child_cleanup_failure']=self.redact(str(exc))[:512]
                elif child is not None and status is None:status=child.wait()
        try:after=observe_now()
        except Exception as exc:
            if guard is None:guard={}
            guard['post_exit_resource_observation_failure']=type(exc).__name__
        if target_limit is not None and child is not None and child.poll() is not None:
            try:
                target_final,present=sample_target_disk(target_limit,records=target_records)
                assert present
                max_target=max(max_target,target_final)
            except Exception as exc:
                if guard is None:guard={}
                guard['post_exit_stable_target_error']=self.redact(str(exc))[:512]
        if target_limit is not None and target_final is None:
            if guard is None:guard={}
            guard['post_exit_stable_target_missing']=True
        if after is None or (after is not None and not self.allowed(after)) or max_target>MAX_TARGET:
            if guard is None:guard={}
            guard['post_exit_limit_failure']=True
        log.write_text(self.redact(raw.read_text(errors='replace')).rstrip('\n')+'\n')
        receipt={'name':name,'expected_exit':expected_exit,'argv':[self.redact(x) for x in args],'exit':status,'guard':guard,'initial':before,'final':after,'observed_minimum':minimum,'max_new_fs_bytes':max(peak_used,after['fs_used'] if after is not None else peak_used)-self.start['fs_used'],'elapsed_s':time.monotonic()-start,'target_disk_bytes_max':max_target if target_limit is not None else None,'target_final_stable_bytes':target_final,'target_sample_records':target_records,'own_child_cleanup_signals':cleanup_signals,'raw_log_sha256':sha(raw),'redacted_log_sha256':sha(log)}
        put(self.out/(name+'-step.json'),receipt);self.steps.append(receipt)
        print(name,'exit',status,'guard',bool(guard),flush=True)
        if guard is not None:
            details={'name':name,'exit':status,'guard':guard,'target_sample_records':target_records[-3:],'own_child_cleanup_signals':cleanup_signals,'target_final_stable_bytes':target_final}
            compact=json.dumps(details,sort_keys=True,separators=(',',':'))
            if len(compact.encode())<=4096:print('IGATA_MONITOR_FAILURE '+compact,flush=True)
            else:print('IGATA_MONITOR_FAILURE receipt too large for log bound; see artifact',flush=True)
        if status!=expected_exit or guard is not None or after is None or not self.allowed(after) or max_target>MAX_TARGET:
            if name in ('phase','mapping-only'):
                # The artifact has the complete original/redacted evidence;
                # expose only the driver's bounded, path-redacted compact
                # assertion receipt to the job log for accessible triage.
                compact=[s for s in log.read_text(errors='replace').splitlines() if s.startswith('IGATA_DIAGNOSTIC_FAILURE ')]
                if compact:
                    message=compact[-1].encode('utf-8')
                    print(message.decode('utf-8') if len(message)<=4096 else 'IGATA_DIAGNOSTIC_FAILURE record exceeded log bound; see artifact',flush=True)
                else:
                    print('IGATA_DIAGNOSTIC_FAILURE no compact child record; exact raw log SHA256 '+receipt['raw_log_sha256'],flush=True)
            raise RuntimeError(name+' did not pass bounded execution')
        return receipt,raw

    def build(self,name,src,target,expected_commit,expected_tree,env,flags):
        assert not target.exists(),name+' target not fresh'
        assert git(src,'rev-parse','HEAD')==expected_commit and git(src,'rev-parse','HEAD^{tree}')==expected_tree and not git(src,'status','--porcelain')
        assert sha(src/'Cargo.lock')==LOCK_SHA
        receipt,raw=self.run(name,['cargo','build','--locked','--offline','--release','--bin','igata','-j1'],cwd=src,
                            env={**env,'CARGO_NET_OFFLINE':'true','CARGO_TARGET_DIR':str(target)},timeout=420,target_limit=target)
        binary=target/'release/igata';compiled='Compiling igata v' in raw.read_text(errors='replace');target_bytes=disk_bytes(target)
        assert compiled and binary.is_file() and target_bytes<=MAX_TARGET and not git(src,'status','--porcelain')
        result={'commit':expected_commit,'tree':expected_tree,'binary_sha256':sha(binary),'binary_bytes':binary.stat().st_size,
                'actual_root_compiled':compiled,'exit':0,'source_lock_sha256':sha(src/'Cargo.lock'),'flags':flags,
                'raw_build_log_sha256':receipt['raw_log_sha256'],'target_disk_bytes':target_bytes,'fresh_target':True,
                'method':'separate ordinary locked fresh release target on same standard Hosted runner'}
        dest=self.out/(name+'-build.json');put(dest,result);return binary,dest,result
