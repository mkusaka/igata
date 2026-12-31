#!/usr/bin/env python3
"""Bounded selected workload filtered ordinary/build+test observations, no full guest."""
import argparse,base64,json,hashlib,os,re,subprocess,tempfile,time
from pathlib import Path
from normalize import compare
from guard import sha,put
NAMES=('mpy','qjs','graphviz','sqlite3','lua')
HARNESS={'mpy':'mpy','qjs':'qjs','graphviz':'graphviz','sqlite3':'sqlite','lua':'lua'}
def timed(cmd,env):
    with tempfile.TemporaryFile() as out,tempfile.TemporaryFile() as err:
        start=time.monotonic_ns()
        with subprocess.Popen([str(x) for x in cmd],env=env,stdout=out,stderr=err) as child:
            _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
        elapsed=time.monotonic_ns()-start
        out.seek(0);err.seek(0);o=out.read();e=err.read()
        assert child.returncode==0 and elapsed>0 and usage.ru_maxrss>0
        return {'elapsed_ns':elapsed,'peak_kib':usage.ru_maxrss,'exit':0,'stdout_sha256':hashlib.sha256(o).hexdigest(),'stderr_sha256':hashlib.sha256(e).hexdigest()},o,e
def main():
    p=argparse.ArgumentParser()
    for k in ('base','materials','reference','candidate','inputs','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();a.out.mkdir(exist_ok=False);a.scratch.mkdir(exist_ok=False)
    pins={(x['workload'],x['scope']):x for x in (json.loads(t) for t in (a.materials/'input-pins.jsonl').read_text().splitlines())}
    bins={'A':a.reference,'B':a.candidate};rows=[]
    env={**os.environ,'CARGO_NET_OFFLINE':'true','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0','CARGO_BUILD_JOBS':'1'}
    for i,n in enumerate(NAMES):
        pin=pins[n,'entry-filtered'];inp=a.inputs/(n+'.wasm')
        assert sha(inp)==pin['input_wasm_sha256'] and inp.stat().st_size==pin['input_wasm_bytes']
        harness=a.base/'scripts/workloads'/(HARNESS[n]+'.rs')
        with tempfile.TemporaryDirectory(dir=a.scratch,prefix='selected-workload-') as d:
            root=Path(d);projects={}
            for arm,exe in bins.items():
                dest=root/arm;projects[arm]=dest
                subprocess.run([exe,'compile',inp,'-o',dest,*pin['compile_args']],check=True,timeout=120)
            norm=compare(projects['A'],projects['B'])
            assert norm['normalized_flat_sha256']==norm['reference_flat_sha256'] and norm['runtime_exact_after_helper_removal'] and norm['other_files_exact']
            rec={'workload':n,'scope':'entry-filtered','input_sha256':sha(inp),'compile_args':pin['compile_args'],'harness_sha256':sha(harness),'normalized':norm,'build_plus_test_not_pure_build':True}
            order=('A','B') if i%2==0 else ('B','A')
            for arm in order:
                dest=projects[arm];(dest/'tests').mkdir(exist_ok=True);shutil_data=harness.read_bytes();(dest/'tests/workload.rs').write_bytes(shutil_data)
                target=root/('target-'+arm);assert not target.exists()
                subprocess.run(['cargo','generate-lockfile','--offline','--manifest-path',dest/'Cargo.toml'],env=env,check=True,timeout=60)
                lock=sha(dest/'Cargo.lock')
                e={**env,'IGATA_CASE':n}
                m,o,err=timed(['cargo','test','--locked','--offline','--release','-j1','--manifest-path',dest/'Cargo.toml','--target-dir',target,'--test','workload'],e)
                text=o.decode(errors='strict')
                counts=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',text)
                assert counts==[('1','0','0')] and 'Compiling igata-guest' in err.decode(errors='replace')
                assert (dest/'tests/workload.rs').read_bytes()==shutil_data and sha(dest/'Cargo.lock')==lock
                rec[arm]={'measure':m,'tests':[1,0,0],'lock_sha256':lock,'manifest_sha256':sha(dest/'Cargo.toml'),'fresh_target':True,'raw_test_stdout_b64':base64.b64encode(o).decode('ascii'),'raw_test_stderr_sha256':hashlib.sha256(err).hexdigest()}
            assert rec['A']['lock_sha256']==rec['B']['lock_sha256']
            rec['order']=list(order);rows.append(rec);put(a.out/(n+'.json'),rec)
    put(a.out/'completion.json',{'actual':True,'scope':'five entry-filtered ordinary build+test, not pure compile/runtime or full-module','rows':rows,'compiler_sha256':{k:sha(v) for k,v in bins.items()},'candidate_adopted':False})
if __name__=='__main__':main()
