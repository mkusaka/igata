"""One setup-only standard runner footprint preflight; no candidate or proof."""
import argparse,json,os,pathlib,sys,time
from guard import Runner,sha,put,command,RUST,CARGO,MAX_ARTIFACT
from footprint import snapshot,oom_counters,CATEGORIES,STABLE,BETA
from identity_observe import observe,accepted,EXPECTED_COMPONENTS
BUNDLE='https://github.com/model-checking/kani/releases/download/kani-0.69.0/kani-0.69.0-x86_64-unknown-linux-gnu.tar.gz'
BUNDLE_SHA='1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35'
BETA_VERSION='rustc 1.102.0-beta.1 (0330530c0 2026-12-21)'
KANI_VERSION='Kani Rust Verifier 0.69.0 (standalone)\nCBMC 6.11.0'

class FootprintRunner(Runner):
    def __init__(self,scratch,out):
        self.baseline_oom=oom_counters();self.samples=[];self.last_sample=0.;self.phase='initial';self.started=time.monotonic()
        super().__init__(scratch,out,[scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE')]);self.deadline=min(self.deadline,time.monotonic()+13*60)
    def sample(self,phase=None):
        s=snapshot(self.scratch);s.update(phase=phase or self.phase,elapsed_s=round(time.monotonic()-self.started,3));self.samples.append(s);self.last_sample=time.monotonic();return s
    def observe(self):
        obs=super().observe();obs.update(oom_counters())
        if time.monotonic()-self.last_sample>=1:self.sample()
        return obs
    def allowed(self,obs):
        return super().allowed(obs) and all(obs[k]==v for k,v in self.baseline_oom.items())
    def bounded(self,label,argv,env,timeout=240,cwd=None):
        self.phase=label;before=self.sample(label+':before');assert before['complete'];idx=len(self.samples)-1
        try:return self.run(label,argv,cwd=cwd,env=env,timeout=timeout)
        finally:
            try:after=self.sample(label+':after')
            except (OSError,ValueError):after={'complete':False,'components':{}}
            rows=self.samples[idx:];peak={k:max(x['components'][k]['allocated_bytes'] for x in rows) for k in CATEGORIES};peak_total=max(x['total_allocated_bytes'] for x in rows)
            step_receipt=self.out/(label+'-step.json');g=json.loads(step_receipt.read_text()) if step_receipt.is_file() else {}
            view={'stage':label,'before_complete':before['complete'],'after_complete':after['complete'],'before_allocated':before['total_allocated_bytes'],'after_allocated':after.get('total_allocated_bytes'),'sampled_peak_allocated_lower_bound':peak_total,'samples':len(rows),'partial_samples':sum(not x['complete'] for x in rows),'component_allocated_before':{k:x['allocated_bytes'] for k,x in before['components'].items()},'component_allocated_after':{k:x['allocated_bytes'] for k,x in after.get('components',{}).items()},'component_unique_inodes_before':{k:x['unique_inodes'] for k,x in before['components'].items()},'component_unique_inodes_after':{k:x['unique_inodes'] for k,x in after.get('components',{}).items()},'component_sampled_peak_lower_bound':peak,'actual_stage_exit':g.get('exit'),'guard':g.get('guard'),'measured_fs_growth_bytes':g.get('max_new_fs_bytes')}
            put(self.out/(label+'-footprint.json'),view)
            compact('IGATA_KANI_FOOTPRINT_STAGE ',{**view,'guard':bool(view['guard'])})

def compact(prefix,row):
    line=prefix+json.dumps(row,separators=(',',':'),sort_keys=True);assert len(line.encode())<=4096;print(line,flush=True)

def main():
    p=argparse.ArgumentParser()
    for n in ('scratch','out'):p.add_argument('--'+n,type=pathlib.Path,required=True)
    a=p.parse_args();scratch=a.scratch.resolve();out=a.out.resolve();scratch.mkdir(exist_ok=False);out.mkdir(exist_ok=False);tmp=scratch/'tmp';tmp.mkdir();work=scratch/'work';work.mkdir();runner=FootprintRunner(scratch,out)
    state={'status':'setup_unaccepted','scope':'standalone exact tool setup footprint only, no candidate compilation or solver','candidate_compiled':False,'solver_executed':False,'base_toolchain':STABLE,'beta_toolchain':BETA,'identity_observations':[]};stage='initial'
    try:
        assert runner.allowed(runner.start)
        env={**os.environ,'CARGO_HOME':str(scratch/'cargo-home'),'RUSTUP_HOME':str(scratch/'rustup'),'RUSTUP_TOOLCHAIN':'1.101.0','KANI_HOME':str(scratch/'kani-home'),'TMPDIR':str(tmp),'CARGO_BUILD_JOBS':'1','CARGO_INCREMENTAL':'0','PYTHONDONTWRITEBYTECODE':'1'}
        for k in ('CARGO_TARGET_DIR','CARGO_NET_OFFLINE','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS'):env.pop(k,None)
        def inspect(label,kind,cmd,expected=None):
            assert runner.allowed(runner.observe());row=observe(label,kind,cmd,env);state['identity_observations'].append(row);compact('IGATA_KANI_FOOTPRINT_IDENTITY ',row)
            assert runner.allowed(runner.observe());assert row['exit']==0 and row['value'] is not None
            if expected is not None:assert accepted(row,expected)
            return row['value']
        stage='isolated-profile-before';inspect(stage,'profile',['rustup','show','profile'])
        stage='isolated-profile-minimal';runner.bounded(stage,['rustup','set','profile','minimal'],env,cwd=work)
        stage='isolated-profile-confirmed';inspect(stage,'profile',['rustup','show','profile'],'minimal')
        stage='stable-exact';runner.bounded(stage,['rustup','toolchain','install','1.101.0','--profile','minimal'],env,cwd=work)
        stage='stable-rust-version';inspect(stage,'rust-version',['rustc','--version'],RUST)
        stage='stable-cargo-version';inspect(stage,'rust-version',['cargo','--version'],CARGO)
        stage='cli-exact';cli=scratch/'kani-cli';runner.bounded(stage,['cargo','install','--locked','--version','0.69.0','--root',cli,'kani-verifier'],env,timeout=420,cwd=work);env['PATH']=str(cli/'bin')+os.pathsep+env['PATH']
        stage='bundle-exact';bundle=scratch/'kani-bundle.tar.gz';runner.bounded(stage,['curl','--fail','--silent','--show-error','--location','--max-time','120','--proto','=https','--proto-redir','=https','--tlsv1.2',BUNDLE,'-o',bundle],env,timeout=150,cwd=work);assert sha(bundle)==BUNDLE_SHA;state.update(bundle_sha256=sha(bundle),bundle_bytes=bundle.stat().st_size)
        stage='official-setup';runner.bounded(stage,['cargo','kani','setup','--use-local-bundle',bundle],env,timeout=420,cwd=work)
        stage='verify-beta-path';bp=scratch/'rustup'/'toolchains'/BETA;assert bp.is_dir() and (bp/'bin/rustc').is_file()
        stage='verify-beta-version';actual=inspect(stage,'rust-version',[bp/'bin/rustc','--version'],BETA_VERSION)
        stage='verify-kani-version';version=inspect(stage,'kani-version',['kani','--version'],KANI_VERSION)
        stage='verify-beta-components';components=inspect(stage,'components',['rustup','component','list','--installed','--toolchain',BETA],{'known':EXPECTED_COMPONENTS,'unknown_count':0})
        stage='verify-profile-after';inspect(stage,'profile',['rustup','show','profile'],'minimal')
        state.update(beta_version=actual,kani_version=version,beta_components=components['known'])
        assert runner.allowed(runner.observe());state['status']='actual_exact_setup_footprint_complete_no_proofs'
    except Exception as e:state.update(failed_stage=stage,failure_type=type(e).__name__)
    finally:
        try:
            final=runner.observe();stable=runner.sample('final');assert stable['complete'];put(out/'footprint-samples.json',runner.samples)
            state.update(final_host=final,initial_host=runner.start,final_allocated_bytes=stable['total_allocated_bytes'],sampled_peak_allocated_lower_bound=max(x['total_allocated_bytes'] for x in runner.samples),component_sampled_peak_lower_bound={k:max(x['components'][k]['allocated_bytes'] for x in runner.samples) for k in CATEGORIES},max_fs_growth_bytes=max([0,*[x.get('max_new_fs_bytes',0) or 0 for x in runner.steps]]),partial_samples=sum(not x['complete'] for x in runner.samples))
        except Exception as e:state.update(status='setup_unaccepted',footprint_failure=type(e).__name__)
        dest=out/'final-receipt.json';put(dest,state);compact('IGATA_KANI_FOOTPRINT_COMPLETE ',{**state,'final_receipt_sha256':sha(dest)})
    return int(state['status']!='actual_exact_setup_footprint_complete_no_proofs')
if __name__=='__main__':raise SystemExit(main())
