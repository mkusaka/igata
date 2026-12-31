"""One guarded standard Hosted actual wide callback experiment; no source adoption."""
from __future__ import annotations
import argparse, base64, collections, hashlib, json, os, re, shutil, subprocess, sys, traceback, struct
from pathlib import Path
import guard
BASE='48f860fd5d02727d11d75dd12374f394921181eb0f3f74aaec540aed90820d05'
BASE_TREE='fc7840dd1323c85dc714292aafaaf8d9c9962b9fd1481bea0c74c9d884db66cd'
CANDIDATE_TREE='84b813a5343c432b5724eb0d496ef41cf11e8a1147da045853e828d62a502643'
PATCH='7b62a829f3eb99f6874aef0456470299689c41a211f27cb0521884aec0557731'
MOLD_ARCHIVE='9254744b9abdc64614d3a1fdd9b651344f5e41d2519e1a17dc41ff65a37bd76d'
NODE_ARCHIVE='cdeb8670a0c81f51b4dc4ac61919f9b1ad917b304bf8221eb939570663d240f8'
SDK_ARCHIVE='92848e3c1e3ba924d88489232ab916af7e7ff143ae9dd5f0e437ee0ba4e88d72'
RUST_COMMIT='4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25'
CHANGED={'src/lib.rs','src/runtime.rs','src/table_callbacks.rs','src/table_callbacks.in'}
CORE={'runtime':21,'tables':2,'table_callbacks':1,'snapshot':12,'invoke':1,'invoke_scalars':1,'invoke_validation':1,'isolation':1,'import_budget':2}
CASES={'imported':True,'shared':False,'table64':False,'nonnullable':False,'externref':False,'no-table':False,
       'missing-wide':True,'wrong-param':True,'wrong-result':True,'ambiguous':True}
sha=guard.sha;put=guard.put;git=guard.git;command=guard.command

def need(ok,reason):
    if not ok:raise RuntimeError(reason)
def manifest(path):
    return {p.relative_to(path).as_posix():sha(p) for p in sorted(path.rglob('*')) if p.is_file()}
def redacted(receipt,runner):
    return json.loads(runner.redact(json.dumps(receipt)))
def acquire(runner,label,url,path,digest):
    runner.run(label,['curl','--fail','--silent','--show-error','--location','--max-time','150','--proto','=https','--proto-redir','=https','--tlsv1.2',url,'-o',path],timeout=170)
    need(sha(path)==digest,label+' official archive digest mismatch')
PRIOR='f6f59191f97294d4317ff35fd1527d814af363c8b9f872cd96fbe88311212148'
PRIOR_COMPILER='f96cd3d07a15da46ff20bd13572f2f812373b5e83638f95e6101525d65c3cfe4'
SUITES={'igata':46,**CORE,'c_api':22}
BENCH='callback_slot_dispatch_cost'
NAME=re.compile(r'^[A-Za-z0-9_:.\-]{1,180}$')

def validate_prior(materials):
    p=materials/'second-attempt.json'
    need(sha(p)==PRIOR,'prior actual receipt identity')
    d=json.loads(p.read_text());r=d['actual_compact_result']
    need(d['run_id']==53018371212 and d['job_id']==164165111540 and not d['candidate_adopted']
         and r['candidate_tree']==CANDIDATE_TREE and r['compiler_sha256']==PRIOR_COMPILER
         and r['valid_negative_inputs']==10 and r['arity_negative']['actual_wrong_result_rejected'] is True
         and r['arity_negative']['exact_only_selector_mutation'] is True
         and r['failure']['reason']=='listed/actual case inventory mismatch' and r['failure']['last_step']=='core-tests'
         and set(r['cases'])=={'positive-0','positive-3',*CASES}
         and all(x['exit']==0 for x in r['cases'].values())
         and r['cases']['positive-0']['packages']==1 and r['cases']['positive-3']['packages']==5
         and r['graph_summary']['positive-3']['all_local'] is True
         and all(r['cases'][k]['packages']==1 and
                 ((r['cases'][k]['full_type_map'] is not None and r['cases'][k]['full_type_map'][2]=='None') if legacy
                  else r['cases'][k]['full_type_map'] is None) for k,legacy in CASES.items())
         and all(x['exit']==0 and not x['guard'] for x in d['stages'])
         and len(d['stages'])==65,'prior actual scoped wide/negative/arity controls not established')

def native_elf(path):
    with path.open('rb') as f:h=f.read(64)
    return (len(h)==64 and h[:6]==b'\x7fELF\x02\x01' and struct.unpack_from('<H',h,16)[0] in (2,3)
            and struct.unpack_from('<H',h,18)[0]==62 and os.access(path,os.X_OK))

def build_artifacts(log,src,dev,elf=native_elf):
    tests={};compiler=None;finish=[]
    for line in log.splitlines():
        if not line.startswith('{'):continue
        event=json.loads(line)
        if event.get('reason')=='build-finished':
            finish.append(event.get('success'));continue
        if event.get('reason')!='compiler-artifact' or not event.get('executable'):continue
        target=event['target'];name=target['name'];kind=target['kind']
        if name not in SUITES:continue
        need(Path(event['manifest_path']).resolve(strict=True)==(src/'Cargo.toml').resolve(strict=True),'nonlocal test/package artifact')
        path=Path(event['executable']).resolve(strict=True)
        need(path.is_relative_to(dev.resolve()) and path.is_file() and elf(path),'wrong machine or outside scoped target')
        profile=event['profile']
        if profile['test'] is True:
            need(name not in tests and kind==(['lib'] if name=='igata' else ['test']),'duplicate or incorrect test inventory artifact')
            tests[name]=path
        elif name=='igata' and kind==['bin']:
            need(compiler is None,'duplicate native compiler artifact');compiler=path
        else:
            raise RuntimeError('unexpected relevant executable artifact')
    need(finish==[True] and set(tests)==set(SUITES) and compiler is not None and len(set(tests.values()))==len(tests),
         'incomplete actual no-run artifact inventory')
    return tests,compiler

def list_tests(output):
    lines=re.findall(r'(?m)^([^\n]+): test$',output)
    summaries=re.findall(r'(?m)^(\d+) tests?, 0 benchmarks?$',output)
    need(len(summaries)==1 and int(summaries[0])==len(lines)
         and len(set(lines))==len(lines) and all(NAME.fullmatch(x) for x in lines)
         and not re.search(r'(?m)^\S+: benchmark$',output),'exact executable list is missing, duplicated or malformed')
    return sorted(lines)

def exact_test(name,total,output):
    need(NAME.fullmatch(name) is not None and total>=1,'invalid requested exact test')
    # Nested cargo/guest stdout may be literally appended to the test name:
    # require the top-level named start and one final successful summary,
    # rather than assuming that the printed "ok" is on the same line.
    started=re.findall(r'(?m)^test ([A-Za-z0-9_:.\-]+) \.\.\.(?:\s|$)',output)
    summaries=re.findall(r'(?m)^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [0-9.]+s$',output)
    last=output.rstrip().splitlines()[-1] if output.strip() else ''
    need(started==[name] and re.findall(r'(?m)^running (\d+) tests?$',output)==['1']
         and summaries==[('ok','1','0','0','0',str(total-1))]
         and last.startswith('test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; ')
         and not re.search(r'(?m)^test \S+ \.\.\. (?:FAILED|ignored)(?=\s|,|$)',output),
         'exact selected test result/filtered inventory mismatch')
    return {'name':name,'passed':1,'failed':0,'ignored':0,'filtered':total-1}

def source_names(src,suite):
    data=(src/'tests'/(suite+'.rs')).read_text()
    # The C API timing benchmark has an explicit #[ignore] between test and fn.
    names=re.findall(r'(?m)^#\[test\]\s*\n(?:#\[ignore(?:\s*=\s*"[^"]+")?\]\s*\n)?fn (\w+)\(',data)
    need(len(names)==SUITES[suite],'fixed integration test source inventory differs: '+suite)
    return sorted(names)

def main():
    p=argparse.ArgumentParser()
    for key in ('source','materials','scratch','out'):p.add_argument('--'+key,type=Path,required=True)
    a=p.parse_args();src=a.source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    scratch.mkdir(exist_ok=False);out.mkdir(exist_ok=False)
    runner=guard.Runner(scratch,out,[src,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE'),os.environ.get('HOME'),os.environ.get('CARGO_HOME'),os.environ.get('RUSTUP_HOME')])
    abi=scratch/'binding-abi'
    result={'status':'remaining_wide_compatibility_not_verified','candidate_adopted':False,'source':BASE,'regression':{},'prior_receipt_sha256':PRIOR}
    failure=None
    try:
        pins=json.loads((materials/'materials-sha256.json').read_text())
        need(set(pins)=={k for k in manifest(materials) if k!='materials-sha256.json'},'wide material inventory differs')
        need(all(sha(materials/k)==v for k,v in pins.items()),'wide material hashes differ')
        validate_prior(materials)
        need(git(src,'rev-parse','HEAD')==BASE and git(src,'rev-parse','HEAD^{tree}')==BASE_TREE and not git(src,'status','--porcelain'),'immutable baseline differs')
        candidate_patch=scratch/'candidate.patch'
        candidate_patch.write_bytes(base64.b64decode((materials/'candidate.patch.b64').read_bytes().replace(b'\n',b''),validate=True))
        need(sha(candidate_patch)==PATCH and sha(src/'Cargo.lock')==guard.LOCK_SHA,'candidate/lock digest mismatch')
        runner.run('patch-check',['git','-C',src,'apply','--index','--check',candidate_patch],timeout=30)
        runner.run('patch-apply',['git','-C',src,'apply','--index','--whitespace=error-all',candidate_patch],timeout=30)
        need(git(src,'write-tree')==CANDIDATE_TREE and set(git(src,'diff','--cached','--name-only').splitlines())==CHANGED,'candidate delta/tree differs')
        runner.run('local-experiment-commit',['git','-C',src,'-c','user.name=Igata experiment runner','-c','user.email=igata-experiment@example.invalid','commit','--no-gpg-sign','-m','Isolated wide callback experiment'],timeout=30)
        revision=git(src,'rev-parse','HEAD');need(git(src,'rev-parse','HEAD^')==BASE and git(src,'rev-parse','HEAD^{tree}')==CANDIDATE_TREE,'candidate commit identity differs')
        result.update(candidate_commit=revision,candidate_tree=CANDIDATE_TREE,patch_sha256=PATCH)
        tools=scratch/'tools';tools.mkdir()
        testtmp=scratch/'tests-tmp';testtmp.mkdir()
        env={**os.environ,'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_BUILD_JOBS':'1','CARGO_PROFILE_DEV_DEBUG':'0','RUSTFLAGS':'-C link-arg=-fuse-ld=mold','TMPDIR':str(testtmp),'PYTHONDONTWRITEBYTECODE':'1'}
        for k in ('CARGO_TARGET_DIR','CARGO_NET_OFFLINE','CARGO_BUILD_TARGET'):env.pop(k,None)
        runner.run('rust-toolchain',['rustup','toolchain','install','1.101.0','--profile','minimal'],env=env,timeout=180)
        rust=command(['rustc','-Vv'],env=env);need(RUST_COMMIT in rust and 'host: x86_64-unknown-linux-gnu' in rust and command(['cargo','--version'],env=env)==guard.CARGO,'pinned rust identity differs')
        mold=tools/'mold.tar.gz'
        acquire(runner,'fetch-mold','https://github.com/rui314/mold/releases/download/v3.1.0/mold-3.1.0-x86_64-linux.tar.gz',mold,MOLD_ARCHIVE)
        runner.run('extract-mold',['tar','-xzf',mold,'-C',tools],timeout=60)
        mold_bin=tools/'mold-3.1.0-x86_64-linux/bin/mold'
        need(sha(mold_bin)==guard.MOLD_SHA and command([mold_bin,'--version'])==guard.MOLD_VERSION,'mold executable identity differs')
        node_tar=tools/'node.tar.xz';node_dir=tools/'node';node_dir.mkdir()
        acquire(runner,'fetch-node','https://nodejs.org/dist/v22.23.5/node-v22.23.5-linux-x64.tar.xz',node_tar,NODE_ARCHIVE)
        runner.run('extract-node',['tar','-xJf',node_tar,'--strip-components=2','-C',node_dir,'node-v22.23.5-linux-x64/bin/node'],timeout=60)
        node=node_dir/'node';need(command([node,'-p',"process.version+' '+process.platform+' '+process.arch"])=='v22.23.5 linux x64','wrong Node reference')
        sdk_tar=tools/'wasi-sdk.tar.gz';sdk=tools/'wasi-sdk';sdk.mkdir()
        acquire(runner,'fetch-sdk','https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-35/wasi-sdk-35.0-x86_64-linux.tar.gz',sdk_tar,SDK_ARCHIVE)
        runner.run('extract-sdk',['tar','-xzf',sdk_tar,'--strip-components=1','-C',sdk],timeout=60)
        sdk_version=command([sdk/'bin/clang','--version']);need('23.1.6' in sdk_version,'SDK compiler version differs')
        env.update(PATH=str(mold_bin.parent)+':'+str(node_dir)+':'+env['PATH'],WASI_SDK_PATH=str(sdk))
        put(out/'toolchain.json',{'rustc':rust,'cargo':guard.CARGO,'mold':guard.MOLD_VERSION,'mold_sha256':sha(mold_bin),
            'node':'v22.23.5 linux x64','node_binary_sha256':sha(node),'wasi_clang':sdk_version,
            'sdk_archive_sha256':SDK_ARCHIVE,'node_archive_sha256':NODE_ARCHIVE,'cc':command(['cc','--version']),'cxx':command(['c++','--version'])})
        runner.run('locked-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],cwd=src,env=env,timeout=180)
        env['CARGO_NET_OFFLINE']='true'
        target=scratch/'release-target'
        compiler,_,build=runner.build('candidate',src,target,revision,CANDIDATE_TREE,env,{'rustflags':env['RUSTFLAGS'],'offline':True})
        result['compiler_sha256']=sha(compiler)
        need(result['compiler_sha256']==PRIOR_COMPILER,'new exact compiler bytes differ from two actual previous runs')
        guard.MAX_TARGET=512*1024**2
        dev=scratch/'dev-target'
        need(not dev.exists(),'nonfresh native compatibility target')
        flags=['cargo','test','--locked','--offline','-j1','--target-dir',dev,'--lib']
        for name in (*CORE,'c_api'):flags.extend(['--test',name])
        _,raw=runner.run('native-build-no-run',[*flags,'--no-run','--message-format=json'],cwd=src,env=env,timeout=900,target_limit=dev)
        tests,dev_compiler=build_artifacts(raw.read_text(),src,dev)
        dev_sha=sha(dev_compiler);result['native_dev_compiler_sha256']=dev_sha
        for suite in sorted(SUITES):
            path=tests[suite];digest=sha(path)
            _,listed=runner.run(suite+'-list',[path,'--list'],cwd=src,env=env,timeout=60)
            _,ignored=runner.run(suite+'-ignored-list',[path,'--list','--ignored'],cwd=src,env=env,timeout=60)
            names=list_tests(listed.read_text());skipped=list_tests(ignored.read_text())
            wanted=[BENCH] if suite=='c_api' else []
            need(len(names)==SUITES[suite] and skipped==wanted and set(skipped)<=set(names),'unexpected test or ignored inventory: '+suite)
            if suite!='igata':need(names==source_names(src,suite),'actual test/source inventory differs: '+suite)
            rows=[]
            for i,name in enumerate(x for x in names if x not in skipped):
                need(sha(path)==digest and sha(dev_compiler)==dev_sha,'native artifact changed from Cargo JSON')
                step,actual=runner.run(suite+'-exact-'+str(i),[path,name,'--exact','--test-threads=1'],cwd=src,env=env,timeout=300)
                rows.append({**exact_test(name,len(names),actual.read_text()),'raw_log_sha256':step['raw_log_sha256']})
            need(sha(path)==digest and len(rows)==len(names)-len(skipped),'incomplete exact suite execution')
            result['regression'][suite]={'passed':len(rows),'ignored':skipped,'failed':0,'complete_inventory':names,
                                        'executable_sha256':digest,'actual_exact_runs':rows}
            print('IGATA_WIDE_REMAINING_SUITE '+json.dumps({'suite':suite,'passed':len(rows),'ignored':skipped,'failed':0},separators=(',',':')),flush=True)
        need(sum(x['passed'] for k,x in result['regression'].items() if k not in ('igata','c_api'))==42
             and result['regression']['igata']['passed']==46 and result['regression']['c_api']['passed']==21,'full compatibility scopes not established')
        runner.run('binding-recipe',['python3','-B',materials/'binding-abi-serial.py',src/'scripts/binding-abi-check.py','--case','recipe','--compiler',compiler,'--output',abi],cwd=src,env=env,timeout=420,target_limit=abi/'cargo-target')
        rec=json.loads((abi/'receipt.json').read_text());lock=src/'recipes/abi/igata.lock';expected=json.loads(lock.read_text())
        need(rec['status']=='verified_actual_generated_binding_fixture' and rec['actual_test']=={'passed':2,'failed':0}
             and rec['lock_sha256']==sha(lock) and rec['api_sha256']==expected['api_sha256'] and rec['wasm_sha256']==expected['wasm_sha256']
             and all(rec['stages'][k]['exit']==0 for k in ('build','test','package'))
             and all(rec['stages'][k]['exit']==101 for k in ('data-as-slot','slot-as-data','wrong-signature')),'legacy B02 locked actual ABI/package/negative gate')
        result['binding_abi']={'actual_pass':2,'compile_fail_controls':3,'lock_sha256':rec['lock_sha256'],'api_sha256':rec['api_sha256'],'wasm_sha256':rec['wasm_sha256'],'package_sha256':rec['package_sha256'],'receipt_sha256':sha(abi/'receipt.json')}
        need(sha(compiler)==PRIOR_COMPILER and sha(dev_compiler)==dev_sha and git(src,'rev-parse','HEAD^{tree}')==CANDIDATE_TREE and sha(src/'Cargo.lock')==guard.LOCK_SHA and not git(src,'status','--porcelain','--untracked-files=no'),'candidate source or compiled artifacts changed')
        result['status']='remaining_wide_compatibility_gates_passed_not_adopted'
    except Exception as exc:
        failure=runner.redact(str(exc))[:800];frame=traceback.extract_tb(exc.__traceback__)[-1]
        result['failure']={'type':type(exc).__name__,'reason':failure,'file':Path(frame.filename).name,'line':frame.lineno,'last_step':runner.steps[-1]['name'] if runner.steps else None}
    finally:
        for f in sorted(abi.glob('*.log')):
            (out/('binding-abi-'+f.name)).write_text(runner.redact(f.read_text(errors='replace')))
        if (abi/'receipt.json').is_file():
            (out/'binding-abi-receipt.json').write_text(runner.redact((abi/'receipt.json').read_text()))
        put(out/'experiment-result.json',redacted(result,runner))
        put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'steps':runner.steps,'limits':{'free_min':guard.MIN_FREE,'ram_min':guard.MIN_RAM,'fs_growth_max':guard.MAX_FS_GROWTH,'release_target_max':256*1024**2,'dev_target_max':512*1024**2},'candidate_adopted':False})
        files=manifest(out);size=sum(p.stat().st_size for p in out.rglob('*') if p.is_file())
        put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size})
        need(size+(out/'artifact-manifest.json').stat().st_size<=guard.MAX_ARTIFACT,'bounded raw artifact limit')
        compact={k:result.get(k) for k in ('status','candidate_adopted','candidate_tree','compiler_sha256','prior_receipt_sha256','binding_abi','failure')}
        compact['regression']={k:{'passed':v['passed'],'ignored':v['ignored'],'failed':v['failed'],'executable_sha256':v['executable_sha256']} for k,v in result['regression'].items()}
        line='IGATA_WIDE_REMAINING_RESULT '+json.dumps(compact,separators=(',',':'))
        need(len(line.encode())<=4096,'compact remaining result exceeds bound');print(line,flush=True)
    if failure:raise RuntimeError(failure)
if __name__=='__main__':main()
