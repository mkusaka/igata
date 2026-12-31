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
MIN_FREE=42*1024**3//10
MIN_RAM=4*1024**3
MAX_FS_GROWTH=768*1024**2
MAX_TARGET=256*1024**2
MAX_ARTIFACT=8*1024**2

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

class Runner:
    def __init__(self,scratch,out,paths):
        self.scratch=scratch;self.out=out;self.redactions=sorted({str(x) for x in paths if x},key=len,reverse=True)
        self.start=self.observe();self.steps=[];self.observations={}
    def redact(self,value):
        text=str(value)
        for i,path in enumerate(self.redactions):text=text.replace(path,f'<runner-path-{i}>')
        return text
    def observe(self):
        disk=shutil.disk_usage(self.scratch);memory=available_memory();cgroup=cgroup_headroom()
        return {'fs_free':disk.free,'fs_used':disk.used,'mem_available':memory,'cgroup_headroom':cgroup}
    def allowed(self,obs):
        return obs['fs_free']>=MIN_FREE and obs['fs_used']-self.start['fs_used']<=MAX_FS_GROWTH and obs['mem_available']>=MIN_RAM and (obs['cgroup_headroom'] is None or obs['cgroup_headroom']>=MIN_RAM)
    def run(self,name,args,cwd=None,env=None,timeout=420,target_limit=None):
        before=self.observe();assert self.allowed(before),(name,'start guard',before)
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
        receipt={'name':name,'argv':[self.redact(x) for x in args],'exit':status,'guard':guard,'initial':before,'final':after,'observed_minimum':minimum,'max_new_fs_bytes':max(peak_used,after['fs_used'] if after is not None else peak_used)-self.start['fs_used'],'elapsed_s':time.monotonic()-start,'target_disk_bytes_max':max_target if target_limit is not None else None,'target_final_stable_bytes':target_final,'target_sample_records':target_records,'own_child_cleanup_signals':cleanup_signals,'raw_log_sha256':sha(raw),'redacted_log_sha256':sha(log)}
        put(self.out/(name+'-step.json'),receipt);self.steps.append(receipt)
        print(name,'exit',status,'guard',bool(guard),flush=True)
        if guard is not None:
            details={'name':name,'exit':status,'guard':guard,'target_sample_records':target_records[-3:],'own_child_cleanup_signals':cleanup_signals,'target_final_stable_bytes':target_final}
            compact=json.dumps(details,sort_keys=True,separators=(',',':'))
            if len(compact.encode())<=4096:print('IGATA_MONITOR_FAILURE '+compact,flush=True)
            else:print('IGATA_MONITOR_FAILURE receipt too large for log bound; see artifact',flush=True)
        if status!=0 or guard is not None or after is None or not self.allowed(after) or max_target>MAX_TARGET:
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

def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','materials','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();base=a.baseline_source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    assert not scratch.exists();scratch.mkdir();out.mkdir(exist_ok=True)
    runner=Runner(scratch,out,[base,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')]);failure=None
    try:
        assert runner.allowed(runner.start)
        pins=json.loads((materials/'source-pins.json').read_text());manifest=json.loads((materials/'materials-sha256.json').read_text())
        for name,digest in manifest.items():assert sha(materials/name)==digest,name
        assert git(base,'rev-parse','HEAD')==pins['remote_baseline'] and git(base,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(base,'status','--porcelain')
        assert sha(base/'Cargo.lock')==pins['lock_sha256']==LOCK_SHA
        env={**os.environ,'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0','RUSTFLAGS':'-C link-arg=-fuse-ld=mold','CARGO_BUILD_JOBS':'1'}
        env.pop('IGATA_RESERVATION_PROBE',None);env.pop('IGATA_RESERVATION_SMAPS',None);env.pop('CARGO_NET_OFFLINE',None)
        assert command(['rustc','--version'],env=env)==RUST and command(['cargo','--version'],env=env)==CARGO
        assert 'host: x86_64-unknown-linux-gnu' in command(['rustc','-Vv'],env=env)
        mold=Path(shutil.which('mold',path=env['PATH']));assert sha(mold)==MOLD_SHA and command(['mold','--version'],env=env)==MOLD_VERSION
        flags={'cargo':'build --locked --offline --release --bin igata -j1','cargo_version':CARGO.removeprefix('cargo '),'rustc':RUST.removeprefix('rustc '),'mold':'3.1.0','incremental':0,'profile_dev_debug':0,'release':'thin LTO, one codegen unit','rustflags':env['RUSTFLAGS']}
        put(out/'toolchain.json',{'rustc_verbose':command(['rustc','-Vv'],env=env),'cargo':CARGO,'mold':MOLD_VERSION,'mold_binary_sha256':MOLD_SHA,'flags':flags,'runner_os':os.environ.get('RUNNER_OS'),'runner_arch':os.environ.get('RUNNER_ARCH'),'run_id':os.environ.get('GITHUB_RUN_ID'),'run_attempt':os.environ.get('GITHUB_RUN_ATTEMPT')})
        src=scratch/'probe-source';runner.run('worktree',['git','-C',base,'worktree','add','--detach',src,pins['remote_baseline']],timeout=60)
        commits=[]
        for patch,expected,stage in [('normal.patch',pins['normal_tree'],'normal'),('diagnostic.patch',pins['diagnostic_tree'],'diagnostic')]:
            file=materials/patch;assert sha(file)==pins['patch_sha256'][patch]
            runner.run(stage+'-patch-check',['git','-C',src,'apply','--unidiff-zero','--index','--check',file],timeout=30)
            runner.run(stage+'-patch-apply',['git','-C',src,'apply','--unidiff-zero','--index','--whitespace=error-all',file],timeout=30)
            assert git(src,'write-tree')==expected;git(src,'diff','--cached','--check')
            runner.run(stage+'-local-commit',['git','-C',src,'-c','user.name=Igata diagnostic runner','-c','user.email=igata-diagnostic@example.invalid','commit','--no-gpg-sign','-m','Inert isolated '+stage+' material'],timeout=30)
            revision=git(src,'rev-parse','HEAD');assert git(src,'rev-parse','HEAD^{tree}')==expected and not git(src,'status','--porcelain');commits.append(revision)
        assert git(src,'rev-parse',commits[0]+'^')==pins['remote_baseline'] and git(src,'rev-parse',commits[1]+'^')==commits[0]
        lua=scratch/'lua.wasm';runner.run('lua-fetch',['curl','--fail','--silent','--show-error','--location','--retry','3','--proto','=https','--proto-redir','=https','--tlsv1.2',LUA_URL,'-o',lua],timeout=90)
        assert lua.stat().st_size==520025 and sha(lua)==LUA_SHA
        runner.run('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=base,env=env,timeout=180)
        A,ar,aa=runner.build('reference',base,scratch/'target-reference',pins['remote_baseline'],pins['baseline_tree'],env,flags)
        B,br,bb=runner.build('probe',src,scratch/'target-probe',commits[1],pins['diagnostic_tree'],env,flags)
        assert aa['binary_sha256']!=bb['binary_sha256'] and git(src,'diff','--name-only',pins['remote_baseline'],commits[0]).splitlines()==['src/lower.rs']
        assert set(git(src,'diff','--name-only',commits[0],commits[1]).splitlines())=={'src/lib.rs','src/lower.rs','src/reservation_probe.rs'}
        identity={'baseline_commit':pins['remote_baseline'],'baseline_tree':pins['baseline_tree'],'normal_commit':commits[0],'normal_tree':pins['normal_tree'],'probe_commit':commits[1],'probe_tree':pins['diagnostic_tree'],'reference_sha256':sha(A),'probe_sha256':sha(B),'same_runner_reference_and_probe_builds':True,'lock_sha256':LOCK_SHA}
        ir=out/'identity.json';put(ir,identity)
        tmp=scratch/'generated';tmp.mkdir()
        args=['python3',materials/'driver.py','--source',src,'--baseline',A,'--probe',B,'--baseline-receipt',ar,'--probe-receipt',br,'--identity',ir,'--lua',lua,'--tmp',tmp]
        # Run the full diagnostics and the mapping-only observations as
        # distinct result sets, never treating the probe elapsed as official timing.
        statuses=[]
        for name,extra in [('phase',[]),('mapping-only',['--smaps'])]:
            try:
                runner.run(name,[*args,'--out',out/name,*extra],env={**env,'CARGO_NET_OFFLINE':'true'},timeout=120);statuses.append(True)
            except RuntimeError as e:
                statuses.append(False)
                if not runner.allowed(runner.observe()):raise
                print('diagnostic stage failed; retained any partial raw data:',runner.redact(e),flush=True)
        assert statuses==[True,True]
        a_result=json.loads((out/'phase/completion.json').read_text());b_result=json.loads((out/'mapping-only/completion.json').read_text())
        assert (a_result['runs'],a_result['pairs'],b_result['runs'],b_result['pairs'])==(32,16,4,2)
        assert not a_result['official_performance'] and not b_result['official_performance'] and not a_result['separate_smaps_observation'] and b_result['separate_smaps_observation']
        put(out/'diagnostic-completion.json',{'primary_phase_diagnostics':a_result,'separate_mapping_observations':b_result,'identity_sha256':sha(ir),'official_performance':False,'candidate_adopted':False})
    except Exception as e:
        failure=runner.redact(repr(e))
        if not (out/'failure.json').exists():put(out/'failure.json',{'failure':failure,'official_performance':False,'candidate_adopted':False})
    # Failure payloads may contain standard runner paths (never publish them).
    for p in out.rglob('failure.json'):
        data=p.read_text();redacted=runner.redact(data)
        if redacted!=data:
            original=sha(p);value=json.loads(redacted);value['unredacted_original_sha256']=original;p.write_text(json.dumps(value,indent=2,sort_keys=True)+'\n')
    put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'min_free_bytes':MIN_FREE,'min_ram_bytes':MIN_RAM,'max_growth_bytes':MAX_FS_GROWTH,'max_target_bytes':MAX_TARGET,'steps':runner.steps,'failure':failure,'official_performance':False,'candidate_adopted':False})
    files={p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*')) if p.is_file()}
    size=sum(p.stat().st_size for p in out.rglob('*') if p.is_file());put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size,'includes_compiler_or_generated_source':False})
    assert size<=MAX_ARTIFACT,'raw diagnostic output too large for bounded artifact'
    if failure:raise RuntimeError(failure)

if __name__=='__main__':main()
