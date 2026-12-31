"""One non-timed actual Kani replay on the exact isolated i32-add helper candidate."""
import argparse,base64,hashlib,importlib.util,json,os,pathlib,shutil,sys,time
from guard import Runner,sha,put,git,command,RUST,CARGO,MOLD_SHA,MOLD_VERSION,LOCK_SHA,MAX_ARTIFACT
from check_receipts import verify_same,verify_terminal,verify_chain
CANDIDATE='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
BASE='11a0dc7f72857f52fcef4956f937b55cbff9bb74cfd7cadb103689e26cebccba'
PINS_SHA='a234c4837dce372637f44716f7cce17cd4db3f54ae904d43e2a652d0958e28ba'
PATCH_SHA='1b7343cccaf9b640a52bbb85973f61f9f789ba6c74a7dd310a469cbc739bddd0'
B64_SHA='86304ae222e6665cc088b137f70221911e1613994f1d78a15a91dfb24a875ab2'
RESIDUAL_SHA='5aa4c84c7d40aea5708086012550388bb7d86a68a045ab45fb561b55c8e59ad6'
BUNDLE_SHA='1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35'
BUNDLE='https://github.com/model-checking/kani/releases/download/kani-0.69.0/kani-0.69.0-x86_64-unknown-linux-gnu.tar.gz'


def acquire(runner,name,url,path,digest):
    runner.run(name,['curl','--fail','--show-error','--silent','--location','--max-time','120','--proto','=https','--proto-redir','=https','--tlsv1.2',url,'-o',path],timeout=150);assert sha(path)==digest,name


def safe_collect(proofs,out,runner):
    dest=out/'proofs';dest.mkdir(exist_ok=False);inventory={}
    if proofs.is_dir():
        for label in ('chain','same-slot','terminal32','terminal64'):
            root=proofs/label
            if not root.is_dir():continue
            for p in sorted(root.iterdir()):
                if p.suffix not in ('.json','.log','.rs','.wat'):continue
                assert p.is_file() and not p.is_symlink()
                target=dest/label/p.name;target.parent.mkdir(exist_ok=True)
                data=p.read_bytes();h=hashlib.sha256(data).hexdigest()
                assert sum(x.stat().st_size for x in out.rglob('*') if x.is_file())+len(data)<=MAX_ARTIFACT-1024*1024
                target.write_bytes(data);inventory[str(target.relative_to(dest))]={'sha256':h,'bytes':len(data)}
                assert runner.allowed(runner.observe())
    put(out/'proof-raw-inventory.json',inventory)
    return len(inventory)


def compact(prefix,row):
    line=prefix+json.dumps(row,sort_keys=True,separators=(',',':'));assert len(line.encode())<=4096;print(line,flush=True)


def main():
    p=argparse.ArgumentParser()
    for k in ('baseline-source','control','scratch','out'):p.add_argument('--'+k,type=pathlib.Path,required=True)
    a=p.parse_args();src=a.baseline_source.resolve();control=a.control.resolve();scratch=a.scratch.resolve();out=a.out.resolve();scratch.mkdir(exist_ok=False);out.mkdir(exist_ok=False);proofs=scratch/'proofs';proofs.mkdir();runner=Runner(scratch,out,[scratch,out,src,control]);runner.deadline=min(runner.deadline,time.monotonic()+53*60)
    state={'status':'unaccepted','scope':'actual Kani same-slot/terminal32/64/chain exact candidate only; no flush/unrelated/performance/adoption','results':{}};step='identity'
    try:
        material=control/'docs/performance-data/i32-helper-residual-plan';prior=control/'docs/verification-evidence/i32-helper-residual-8-6-actual-success.json'
        assert sha(material/'source-pins.json')==PINS_SHA and sha(material/'candidate.patch.b64')==B64_SHA and sha(prior)==RESIDUAL_SHA
        pins=json.loads((material/'source-pins.json').read_text());old=json.loads(prior.read_text())
        assert pins['candidate_tree']==CANDIDATE and pins['remote_baseline']==BASE and pins['patch_sha256']==PATCH_SHA and old['status']=='actual_isolated_residual_8_proof_6_ordinary_complete_not_adopted' and old['source_identity']['candidate_tree']==CANDIDATE and old['ordinary_total']==4300 and old['candidate_adopted'] is False
        assert git(src,'rev-parse','HEAD')==BASE and git(src,'rev-parse','HEAD^{tree}')==pins['baseline_tree'] and not git(src,'status','--porcelain')
        patch=scratch/'candidate.patch';patch.write_bytes(base64.b64decode((material/'candidate.patch.b64').read_bytes().strip(),validate=True));assert sha(patch)==PATCH_SHA
        runner.run('candidate-patch-check',['git','-C',src,'apply','--unidiff-zero','--index','--check',patch],timeout=30)
        runner.run('candidate-patch-apply',['git','-C',src,'apply','--unidiff-zero','--index','--whitespace=error-all',patch],timeout=30)
        assert git(src,'write-tree')==CANDIDATE;git(src,'diff','--cached','--check')
        runner.run('candidate-local-commit',['git','-C',src,'-c','user.name=Igata experiment runner','-c','user.email=igata-experiment@example.invalid','commit','--no-gpg-sign','-m','Isolated Kani candidate'],timeout=30)
        rev=git(src,'rev-parse','HEAD');assert git(src,'rev-parse','HEAD^{tree}')==CANDIDATE and git(src,'rev-parse','HEAD^')==BASE and not git(src,'status','--porcelain') and set(git(src,'diff','--name-only',BASE,rev).splitlines())==set(pins['normal_delta']);assert all(sha(src/n)==h for n,h in pins['source_hashes'].items())
        state.update(candidate_tree=CANDIDATE,candidate_commit=rev,patch_sha256=PATCH_SHA,lock_sha256=LOCK_SHA);put(out/'candidate-identity.json',state.copy())
        step='toolchain';tmp=scratch/'tmp';tmp.mkdir();env={**os.environ,'CARGO_HOME':str(scratch/'cargo-home'),'RUSTUP_HOME':str(scratch/'rustup'),'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0','CARGO_BUILD_JOBS':'1','TMPDIR':str(tmp),'PYTHONDONTWRITEBYTECODE':'1'}
        for k in ('CARGO_NET_OFFLINE','CARGO_TARGET_DIR','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','IGATA_RESERVATION_PROBE','IGATA_RESERVATION_SMAPS'):env.pop(k,None)
        runner.run('install-pinned-rust',['rustup','toolchain','install','1.101.0','--profile','minimal'],env=env,timeout=240);assert command(['rustc','--version'],env=env)==RUST and command(['cargo','--version'],env=env)==CARGO and 'host: x86_64-unknown-linux-gnu' in command(['rustc','-Vv'],env=env)
        mold_archive=scratch/'mold.tar.gz';mold_root=scratch/'mold';mold_root.mkdir();acquire(runner,'fetch-mold',pins['mold_asset_url'],mold_archive,pins['mold_asset_sha256']);runner.run('extract-mold',['tar','-xzf',mold_archive,'-C',mold_root],timeout=60)
        mold=mold_root/'mold-3.1.0-x86_64-linux/bin/mold';assert sha(mold)==MOLD_SHA and command([mold,'--version'])==MOLD_VERSION;env['PATH']=str(mold.parent)+os.pathsep+env['PATH']
        step='compiler';runner.run('fetch-locked-compiler',['cargo','fetch','--locked'],cwd=src,env=env,timeout=240)
        flags={'rustc':RUST,'cargo':CARGO,'mold':MOLD_VERSION,'rustflags':'-C link-arg=-fuse-ld=mold','release':'unchanged thin LTO, one codegen unit','jobs':1,'offline':True}
        binary,_,build=runner.build('candidate',src,scratch/'compiler-target',rev,CANDIDATE,{**env,'RUSTFLAGS':flags['rustflags']},flags);binary_sha=build['binary_sha256'];state['candidate_binary_sha256']=binary_sha
        step='kani-install';kani_home=scratch/'kani-home';cli=scratch/'kani-cli';kenv={**env,'KANI_HOME':str(kani_home)}
        runner.run('install-kani-cli',['cargo','install','--locked','--version','0.69.0','--root',cli,'kani-verifier'],cwd=src,env=kenv,timeout=900)
        kenv['PATH']=str(cli/'bin')+os.pathsep+kenv['PATH'];bundle=scratch/'kani-bundle.tar.gz';acquire(runner,'fetch-kani-bundle',BUNDLE,bundle,BUNDLE_SHA);runner.run('setup-kani-local-bundle',['cargo','kani','setup','--use-local-bundle',bundle],cwd=src,env=kenv,timeout=480)
        version=command(['kani','--version'],env=kenv);assert '0.69.0' in version;put(out/'toolchain.json',{'rustc':RUST,'cargo':CARGO,'mold':MOLD_VERSION,'kani':version,'bundle_sha256':sha(bundle),'actual_compiler_sha256':binary_sha})
        step='original-result-gate';runner.run('original-result-tests',[sys.executable,'-B',src/'verification/kani/test_results.py'],cwd=src,env=env,timeout=60)
        spec=importlib.util.spec_from_file_location('exact_candidate_kani_result_parser',src/'verification/kani/run.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
        def record(label,record):
            assert sha(binary)==binary_sha and git(src,'rev-parse','HEAD^{tree}')==CANDIDATE and not git(src,'status','--porcelain');state['results'][label]=record;put(out/(label+'-accepted.json'),record);compact('IGATA_HELPER_KANI_STAGE ',{'name':label,**record})
        step='same-slot';same=proofs/'same-slot';cmd=[sys.executable,'-B',src/'verification/kani/optimizer_same_slot.py','--source',src/'src/lower/expressions.rs','--output',same];runner.run('same-slot-prepare',cmd,cwd=src,env=env,timeout=300);runner.run('same-slot-model',[*cmd,'--run-kani'],cwd=src,env=kenv,timeout=760);record('same-slot',verify_same(same,rev,m.require_result))
        for width in (32,64):
            label=f'terminal{width}';step=label;root=proofs/label;cmd=[sys.executable,'-B',src/'verification/kani/optimizer_terminal_literal.py','--source',src/'src/lower/expressions.rs','--output',root];runner.run(label+'-prepare',cmd,cwd=src,env=env,timeout=420);runner.run(label+'-model',[*cmd,'--run-kani','--width',str(width),'--timeout','180'],cwd=src,env=kenv,timeout=1120);record(label,verify_terminal(root,rev,width,m.require_result))
        step='chain';chain=proofs/'chain';runner.run('chain-prepare',[sys.executable,'-B',src/'verification/kani/prepare.py','--output',chain,'--igata-bin',binary,'--compiler-source-revision',rev],cwd=src,env=env,timeout=180);runner.run('chain-model',[sys.executable,'-B',src/'verification/kani/run.py','--output',chain],cwd=src,env=kenv,timeout=760);record('chain',verify_chain(chain,rev,binary_sha,m.require_result))
        assert list(state['results'])==['same-slot','terminal32','terminal64','chain'];state['status']='actual_exact_candidate_kani_replay_complete_not_adopted'
    except Exception as exc:
        state.update(status='unaccepted',failed_stage=step,failure_type=type(exc).__name__)
    finally:
        try:state['diagnostic_files']=safe_collect(proofs,out,runner)
        except Exception as exc:state.update(status='unaccepted',artifact_failure_type=type(exc).__name__)
        dest=out/'final-receipt.json';put(dest,state)
        summary={'status':state['status'],'candidate_tree':state.get('candidate_tree'),'candidate_commit':state.get('candidate_commit'),'candidate_binary_sha256':state.get('candidate_binary_sha256'),'results':{n:x['aggregate_sha256'] for n,x in state['results'].items()},'final_receipt_sha256':sha(dest),'candidate_adopted':False}
        if state['status']=='unaccepted':summary.update(failed_stage=state.get('failed_stage'),failure_type=state.get('failure_type'),artifact_failure_type=state.get('artifact_failure_type'))
        compact('IGATA_HELPER_KANI_COMPLETE ',summary)
    return int(state['status']!='actual_exact_candidate_kani_replay_complete_not_adopted')
if __name__=='__main__':raise SystemExit(main())
