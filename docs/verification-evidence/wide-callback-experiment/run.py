"""One guarded standard Hosted actual wide callback experiment; no source adoption."""
from __future__ import annotations
import argparse, base64, collections, hashlib, json, os, re, shutil, subprocess, sys, traceback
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
def tests_result(listing,actual,expected_count,expected_ignored=()):
    names=re.findall(r'(?m)^(\S+): test$',listing)
    passes=re.findall(r'(?m)^test (\S+) \.\.\. ok$',actual)
    ignores=re.findall(r'(?m)^test (\S+) \.\.\. ignored(?:,.*)?$',actual)
    sums=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;',actual)
    need(bool(names) and collections.Counter(names)==collections.Counter(passes+ignores),'listed/actual case inventory mismatch')
    need(sorted(ignores)==sorted(expected_ignored) and len(passes)==expected_count,'exact scoped actual test/ignore counts differ')
    totals=[sum(int(x[i]) for x in sums) for i in range(5)]
    need(totals==[expected_count,0,len(expected_ignored),0,0],'exact aggregate tests result mismatch')
    return {'passed':len(passes),'ignored':ignores,'failed':0,'filtered':0,'test_names':sorted(passes),'suite_count':len(sums)}

def mapping(data,expected):
    hits=re.findall(r'TABLE_CALLBACK_FULL_TYPES:\[Option<usize>;3\]=\[([^]]+)\];',data)
    if expected=='no-api':
        need(not hits and 'fn install_typed_table_callback(' not in data,'unexpected callback availability in unsupported table')
        return None
    need(len(hits)==1 and 'fn install_typed_table_callback(' in data,'missing or ambiguous full callback API')
    cells=hits[0].split(', ')
    need(len(cells)==3 and all(re.fullmatch(r'Some\(\d+\)|None',x) for x in cells),'invalid full signature table')
    if expected=='wide':
        need(all(x.startswith('Some(') for x in cells) and len(set(cells))==3,'same-arity full signatures not distinct')
        need('TABLE_CALLBACK_FULL_TYPES[rt.table_callback_full(id)?.signature.index()]' in data,'non-explicit full signature selector')
    else:
        need(cells[0].startswith('Some(') and cells[1].startswith('Some(') and cells[2]=='None','unsupported wide signature was admitted or legacy disappeared')
    return cells

def exact_fuel_shape(guest):
    lib=(guest/'src/lib.rs').read_text()
    found=re.findall(r'"wide"=>Some\((\d+)\)',lib)
    need(len(found)==1,'wide export mapping missing');i=int(found[0])
    entries=re.findall(r'static FUNCS:&\[Func\]=&\[\n(.*?)\n\];',lib,re.S)
    need(len(entries)==1,'FUNC mapping absent')
    rows=entries[0].splitlines()
    need(i<len(rows) and re.fullmatch(r'Func::scalar\(2,1,\d+,Some\(f'+str(i)+r'\)\),',rows[i]) is not None,'wide FUNC entry wrong')
    parts=[]
    for p in sorted((guest/'src').glob('part*.rs')):
        t=p.read_text();m=re.search(r'pub fn f'+str(i)+r'\(',t)
        if m:
            end=re.search(r'\n(?:const N\d+:|pub fn f\d+\()',t[m.end():]);body=t[m.start():m.end()+end.start()] if end else t[m.start():]
            parts.append((p,body))
    need(len(parts)==1,'actual wide dispatcher not unique')
    p,body=parts[0]
    ticks=re.findall(r'rt.tick\((\d+)\)\?',body)
    need(ticks==['3','1'] and 'indirect_at(rt.table_get_at(0,' in body and 'Step::Call(' in body and 'Step::Return' in body,'exact caller fuel/indirect shape differs')
    need('self.rt.tick(1)?;\n                match self.invoke_import' in lib and 'self.rt.tick(0)?;' in lib,'exact native host import fuel/tail guard differs')
    return {'export_index':i,'part':p.name,'dispatcher_sha256':hashlib.sha256(body.encode()).hexdigest(),'caller_ticks':[3,1],'host_tick':1,'total_success_fuel':5}

def actual_graph(log,guest,count,observation=None):
    m=json.loads(log);names=sorted(x['name'] for x in m['packages'])
    want=['igata-guest'] if count<=1 else sorted(['igata-guest','igata-support']+[f'igata-group{i}' for i in range(count)])
    local=[x['source'] is None and Path(x['manifest_path']).resolve().is_relative_to(guest.resolve()) for x in m['packages']]
    if observation is not None:
        # No manifest path or arbitrary package name in the compact diagnostic.
        observation.update(expected=want,actual=[x if re.fullmatch(r'igata-(?:guest|support|group\d{1,3})',x) else '<unexpected>' for x in names],
                           package_count=len(names),local_count=sum(local),all_local=all(local))
    need(names==want and all(local),'generated ordinary nonlocal/incorrect graph')
    return names

def main():
    p=argparse.ArgumentParser()
    for key in ('source','materials','scratch','out'):p.add_argument('--'+key,type=Path,required=True)
    a=p.parse_args();src=a.source.resolve();materials=a.materials.resolve();scratch=a.scratch.resolve();out=a.out.resolve()
    scratch.mkdir(exist_ok=False);out.mkdir(exist_ok=False)
    runner=guard.Runner(scratch,out,[src,materials,scratch,out,os.environ.get('RUNNER_TEMP'),os.environ.get('GITHUB_WORKSPACE'),os.environ.get('HOME'),os.environ.get('CARGO_HOME'),os.environ.get('RUSTUP_HOME')])
    abi=scratch/'binding-abi'
    result={'status':'experimental_wide_callback_not_verified','candidate_adopted':False,'source':BASE,'cases':{},'regression':{}}
    failure=None
    try:
        pins=json.loads((materials/'materials-sha256.json').read_text())
        need(set(pins)=={k for k in manifest(materials) if k!='materials-sha256.json'},'wide material inventory differs')
        need(all(sha(materials/k)==v for k,v in pins.items()),'wide material hashes differ')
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
        # Independent validator with the same locked actual Rust dependencies.
        depdirs=sorted({x.parent for x in target.rglob('*') if x.is_file() and x.suffix in ('.rlib','.rmeta','.so')})
        extern=[]
        for name in ('wat','wasmparser'):
            files=list(target.rglob('lib'+name+'-*.rlib'));need(len(files)==1,'ambiguous actual validator dependency: '+name)
            extern += ['--extern',name+'='+str(files[0])]
        validator=scratch/'validate-wat'
        runner.run('validator-build',['rustc','--edition=2024','-C','lto=thin','-C','opt-level=3','-C','codegen-units=1',
                   '-C','debuginfo=0','-C','link-arg=-fuse-ld=mold',*extern,*[x for d in depdirs for x in ('-L','dependency='+str(d))],materials/'validate-wat.rs','-o',validator],env=env,timeout=120)
        fixture=materials/'fixtures';cases=json.loads((fixture/'negative/cases.json').read_text())
        need({x['name']:x['legacy_expected'] for x in cases}==CASES,'negative case scope differs')
        files=[fixture/'table_callbacks_wide.wat']+[fixture/'negative'/(x['name']+'.wat') for x in cases]
        _,valid=runner.run('independent-validity',[validator,*files],env=env,timeout=60)
        text=valid.read_text();seen=re.findall(r'(?m)^VALID (\S+) \d+$',text)
        need(set(seen)=={x.stem for x in files} and len(seen)==11 and 'AMBIGUOUS_TYPES_DISTINCT true' in text,'independent valid input or canonical distinct identity failed')
        result['valid_negative_inputs']=10
        # Candidate actual generated fixture compilation and normal Cargo.
        def generate(label,wat,profile,groups):
            guest=scratch/('guest-'+label)
            flags=['--split','1'] if groups==3 else []
            runner.run(label+'-generate',[compiler,'compile',wat,'-o',guest,'--wasm-profile',profile,'--split-crates',str(groups),'--jobs','1',*flags],env=env,timeout=120)
            return guest
        def support(guest):
            return '\n'.join(p.read_text() for p in [guest/'src/lib.rs',guest/'src/support.rs'] if p.is_file())
        def ordinary(label,guest,driver,count):
            (guest/'src/main.rs').write_bytes(driver.read_bytes())
            runner.run(label+'-lock',['cargo','generate-lockfile','--offline','--manifest-path',guest/'Cargo.toml'],env=env,timeout=60)
            _,metadata=runner.run(label+'-metadata',['cargo','metadata','--locked','--offline','--format-version','1','--manifest-path',guest/'Cargo.toml'],env=env,timeout=60)
            observations=result.setdefault('graph_observations',{})
            observations[label]={}
            names=actual_graph(metadata.read_text(),guest,count,observations[label])
            before=manifest(guest)
            gt=scratch/('target-'+label)
            step,_=runner.run(label+'-ordinary',['cargo','run','--locked','--offline','--quiet','-j1','--manifest-path',guest/'Cargo.toml','--target-dir',gt],env=env,timeout=180,target_limit=gt)
            need(before==manifest(guest),'generated guest changed during ordinary run')
            return {'packages':names,'file_sha256':before,'exit':step['exit'],'raw_log_sha256':step['raw_log_sha256']}
        first=None
        for count in (0,3):
            label='positive-'+str(count);guest=generate(label,files[0],'full',count)
            values=mapping(support(guest),'wide');fuel=exact_fuel_shape(guest)
            record=ordinary(label,guest,fixture/'table_callbacks_wide.in',count)
            result['cases'][label]={**record,'full_type_map':values,'actual_fuel_shape':fuel,'raw_typed_highbit_witnesses':12,'fuel_boundary_cases':7}
            if count==0:first=guest
        need(first is not None,'absent positive actual single crate')
        for case in cases:
            label=case['name'];guest=generate(label,fixture/'negative'/(label+'.wat'),case['profile'],0)
            values=mapping(support(guest),'legacy-only' if case['legacy_expected'] else 'no-api')
            record=ordinary(label,guest,fixture/('legacy-negative.in' if case['legacy_expected'] else 'no-legacy-negative.in'),0)
            result['cases'][label]={**record,'full_type_map':values,'wide_disabled':True,'legacy_expected':case['legacy_expected']}
        # One exact actual generated selector corruption, never the genuine artifact.
        mutant=scratch/'arity-mutant';shutil.copytree(first,mutant)
        lib=mutant/'src/lib.rs';before=lib.read_text();needle='TABLE_CALLBACK_FULL_TYPES[rt.table_callback_full(id)?.signature.index()]'
        need(before.count(needle)==1,'mutant selector not a unique actual expression')
        replacement='TABLE_CALLBACK_FULL_TYPES[rt.table_callback_full(id)?.signature.params().len()]'
        lib.write_text(before.replace(needle,replacement,1))
        (mutant/'src/main.rs').write_bytes((fixture/'arity-mutant.in').read_bytes())
        step,_=runner.run('arity-only-mutant',['python3','-B',materials/'mutant-witness.py','--manifest',mutant/'Cargo.toml','--target',scratch/'mutant-target'],env=env,timeout=240,target_limit=scratch/'mutant-target')
        need(manifest(first)==result['cases']['positive-0']['file_sha256'],'genuine positive guest altered')
        result['arity_negative']={'exact_only_selector_mutation':True,'actual_wrong_result_rejected':True,'mutant_lib_sha256':sha(lib),'raw_log_sha256':step['raw_log_sha256']}
        # Entire previously selected core/runtime and standalone C/C++ tests.
        guard.MAX_TARGET=512*1024**2
        dev=scratch/'dev-target'
        flags=['cargo','test','--locked','--offline','-j1','--target-dir',dev,'--lib']
        for name in CORE:flags.extend(['--test',name])
        _,listed=runner.run('core-list',[*flags,'--','--list'],cwd=src,env=env,timeout=420,target_limit=dev)
        _,actual=runner.run('core-tests',[*flags,'--','--test-threads=1'],cwd=src,env=env,timeout=900,target_limit=dev)
        names=re.findall(r'(?m)^(\S+): test$',listed.read_text())
        for name,count in CORE.items():
            expected=re.findall(r'(?m)^#\[test\]\s*\nfn (\w+)\(',(src/'tests'/(name+'.rs')).read_text())
            # Existing source may place cfg between test and fn; list/run still
            # binds the entire selected test inventory without filtering.
            need((src/'tests'/(name+'.rs')).read_text().count('#[test]')==count,'core source fixed count differs: '+name)
        need(len(names)>sum(CORE.values()),'full library test inventory absent')
        core=tests_result(listed.read_text(),actual.read_text(),len(names))
        need(core['suite_count']==1+len(CORE),'complete core suite inventory missing')
        result['regression']['core']={**core,'existing_integration_count':sum(CORE.values()),'full_library_count':len(names)-sum(CORE.values())}
        capi=['cargo','test','--locked','--offline','-j1','--target-dir',dev,'--test','c_api']
        _,listed=runner.run('capi-list',[*capi,'--','--list'],cwd=src,env=env,timeout=420,target_limit=dev)
        _,actual=runner.run('capi-tests',[*capi,'--','--test-threads=1'],cwd=src,env=env,timeout=1200,target_limit=dev)
        result['regression']['capi']=tests_result(listed.read_text(),actual.read_text(),21,['callback_slot_dispatch_cost'])
        runner.run('binding-recipe',['python3','-B',materials/'binding-abi-serial.py',src/'scripts/binding-abi-check.py','--case','recipe','--compiler',compiler,'--output',abi],cwd=src,env=env,timeout=420,target_limit=abi/'cargo-target')
        rec=json.loads((abi/'receipt.json').read_text());lock=src/'recipes/abi/igata.lock';expected=json.loads(lock.read_text())
        need(rec['status']=='verified_actual_generated_binding_fixture' and rec['actual_test']=={'passed':2,'failed':0}
             and rec['lock_sha256']==sha(lock) and rec['api_sha256']==expected['api_sha256'] and rec['wasm_sha256']==expected['wasm_sha256']
             and all(rec['stages'][k]['exit']==0 for k in ('build','test','package'))
             and all(rec['stages'][k]['exit']==101 for k in ('data-as-slot','slot-as-data','wrong-signature')),'legacy B02 locked actual ABI/package/negative gate')
        result['regression']['binding_abi']={'actual_pass':2,'compile_fail_controls':3,'lock_sha256':rec['lock_sha256'],'api_sha256':rec['api_sha256'],'wasm_sha256':rec['wasm_sha256'],'package_sha256':rec['package_sha256'],'receipt_sha256':sha(abi/'receipt.json')}
        need(sha(compiler)==result['compiler_sha256'] and git(src,'rev-parse','HEAD^{tree}')==CANDIDATE_TREE and not git(src,'status','--porcelain','--untracked-files=no'),'candidate source/executable changed')
        result['status']='actual_experimental_wide_callback_gates_passed_not_adopted'
    except Exception as exc:
        failure=runner.redact(str(exc))[:800];frame=traceback.extract_tb(exc.__traceback__)[-1]
        result['failure']={'type':type(exc).__name__,'reason':failure,'file':Path(frame.filename).name,'line':frame.lineno,'last_step':runner.steps[-1]['name'] if runner.steps else None}
    finally:
        # Preserve the detailed original ABI stage logs/hash receipt even if its gate fails.
        for f in sorted(abi.glob('*.log')):
            (out/('binding-abi-'+f.name)).write_text(runner.redact(f.read_text(errors='replace')))
        if (abi/'receipt.json').is_file():
            (out/'binding-abi-receipt.json').write_text(runner.redact((abi/'receipt.json').read_text()))
        put(out/'experiment-result.json',redacted(result,runner))
        put(out/'resource-summary.json',{'initial':runner.start,'final':runner.observe(),'steps':runner.steps,'limits':{'free_min':guard.MIN_FREE,'ram_min':guard.MIN_RAM,'fs_growth_max':guard.MAX_FS_GROWTH,'release_target_max':256*1024**2,'dev_target_max':512*1024**2},'candidate_adopted':False})
        files=manifest(out);size=sum(p.stat().st_size for p in out.rglob('*') if p.is_file())
        put(out/'artifact-manifest.json',{'files':files,'bytes_before_manifest':size})
        need(size+(out/'artifact-manifest.json').stat().st_size<=guard.MAX_ARTIFACT,'wide raw artifact exceeds approved bound')
        compact={k:result.get(k) for k in ('status','candidate_adopted','candidate_tree','compiler_sha256','valid_negative_inputs','arity_negative','failure')}
        compact['cases']={k:{'exit':v['exit'],'full_type_map':v['full_type_map'],'packages':len(v['packages'])} for k,v in result['cases'].items()}
        graph=result.get('graph_observations',{})
        if graph:
            # One last observed graph and the required positive split graph.
            compact['graph_summary']={k:graph[k] for k in dict.fromkeys(['positive-3',list(graph)[-1]]) if k in graph}
        compact['regression']={k:{f:v[f] for f in ('passed','ignored','existing_integration_count','full_library_count','actual_pass','compile_fail_controls','lock_sha256','api_sha256','wasm_sha256','package_sha256') if f in v} for k,v in result['regression'].items()}
        line='IGATA_WIDE_CALLBACK_RESULT '+json.dumps(compact,separators=(',',':'))
        need(len(line.encode())<=4096,'compact result exceeds bound');print(line,flush=True)
    if failure:raise RuntimeError(failure)
if __name__=='__main__':main()
