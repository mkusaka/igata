#!/usr/bin/env python3
"""Matched ordinary generated guest build/runtime cut. Run only inside approved Hosted guard."""
import argparse,hashlib,json,os,re,random,shutil,statistics,subprocess,tempfile,time
from pathlib import Path
import wasmtime
from normalize import compare
from guard import sha,put
from gr_gate import canonical_runtime_stdout
N=50000
SAMPLES=101
WARMUPS=3
TOTAL=SAMPLES+WARMUPS
SEEDS=(20270108,20270109)
CASES={'legacy':('mix','ring','calls'),'helper-heavy':('add_chain',)}
COSTS={'mix':13,'ring':23,'calls':15,'add_chain':11}
def digest(data):return hashlib.sha256(data).hexdigest()
def measure(args,env=None,cwd=None):
    """Exact wait4 parent measurement, child stdout/stderr bytes separate."""
    with tempfile.TemporaryFile() as out,tempfile.TemporaryFile() as err:
        start=time.monotonic_ns()
        with subprocess.Popen([str(x) for x in args],cwd=cwd,env=env,stdout=out,stderr=err) as child:
            _,status,usage=os.wait4(child.pid,0)
            child.returncode=os.waitstatus_to_exitcode(status)
        elapsed=time.monotonic_ns()-start
        out.seek(0);err.seek(0);o=out.read();e=err.read()
        assert child.returncode==0 and elapsed>0 and usage.ru_maxrss>0,"runtime/build subprocess failed"
        return {'elapsed_ns':elapsed,'peak_kib':usage.ru_maxrss,'exit':child.returncode,'stdout_sha256':digest(o),'stderr_sha256':digest(e)},o,e
def tree(root):
    rows=[]
    for p in sorted(root.rglob('*')):
        assert not p.is_symlink()
        if p.is_file():rows.append([p.relative_to(root).as_posix(),p.stat().st_size,sha(p),p.stat().st_mtime_ns])
        else:assert p.is_dir()
    assert rows
    return rows
def legacy_fixture(base):
    s=(base/'scripts/perf.sh').read_text()
    def one(pattern):
        hits=re.findall(pattern,s,re.S);assert len(hits)==1;return hits[0]
    wat=(base/'tests/fixtures/mix.wat').read_text().rstrip()
    assert wat.endswith(')')
    wat=wat[:-1]+one(r'wat = wat\[:-1\] \+ """(.*?)"""')
    runner=one(r'runner = r"""(.*?)"""\.replace\("@N@"')
    init=one(r'runner = runner\.replace\("@INIT_SERIES@", r"""(.*?)"""\.replace')
    runner=runner.replace('@N@',str(N)).replace('@S@',str(SAMPLES)).replace('@DUMP@','')
    runner=runner.replace('@INIT_SERIES@',init.replace('@INIT_COUNT@',str(TOTAL)))
    assert '@N@' not in runner and '@S@' not in runner and '@INIT_' not in runner and '@DUMP@' not in runner
    return wat,runner
def parse_output(kind,out):
    data=out.decode().splitlines()
    assert len(data)==1+len(CASES[kind])*TOTAL and re.fullmatch(r'init [0-9]+',data[0])
    rows=[]
    for c in CASES[kind]:
        for i in range(TOTAL):
            z=data[1+len(rows)].split()
            assert len(z)==5 and z[0]==c and all(re.fullmatch('[0-9]+',x) for x in z[1:])
            native,guest,value,fuel=map(int,z[1:])
            assert native>0 and guest>0 and 0<=value<=2**32-1 and fuel==4+COSTS[c]*N
            rows.append({'case':c,'sample':i,'warmup':i<WARMUPS,'native_ns':native,'guest_ns':guest,'result':value,'fuel':fuel})
    return int(data[0].split()[1]),rows
def semantic(rows):return [(r['case'],r['sample'],r['result'],r['fuel']) for r in rows]
def ref(n,s):
    for i in range(n,0,-1):
        s=(s+i)&0xffffffff;s=((s<<5)|(s>>27))&0xffffffff
    return s
def parse_boundaries(data):
    lines=data.decode().splitlines();assert len(lines)==72;rows=[]
    for a in (0,1,0x80000000,2**32-1,2**32,2**64-1):
        for n in (1,2,17):
            cost=4+11*n
            for fuel in (0,cost-1,cost,cost+1):
                z=lines[len(rows)].split();assert len(z)==7 and z[0]=='boundary'
                ar,nr,f,tag,remaining,v=map(int,z[1:])
                assert (ar,nr,f)==(a,n,fuel) and tag==int(fuel>=cost) and v==ref(n,a&0xffffffff)
                assert 0<=remaining<=fuel and (fuel<cost or remaining==fuel-cost)
                rows.append([ar,nr,f,tag,remaining,v])
    return rows
def parse_init(data,count):
    lines=data.decode().splitlines()
    assert len(lines)==count and all(re.fullmatch(r'init [0-9]+',x) for x in lines)
    return [int(x.split()[1]) for x in lines]
def nearest(values):
    x=sorted(values);assert x
    return {f'p{k}':x[(len(x)*k-1)//100] for k in (50,95,99)}
def summarize(rows):
    return {c:nearest([x['guest_ns'] for x in rows if x['case']==c and not x['warmup']]) for c in sorted({x['case'] for x in rows})}
def section_data(binary):
    sections=subprocess.check_output(['size','-A',binary])
    readelf=subprocess.check_output(['readelf','-SW',binary])
    nm=subprocess.check_output(['nm','-S','--size-sort','--demangle',binary])
    asm=subprocess.check_output(['objdump','-d','--demangle',binary])
    symbols=[x for x in nm.decode(errors='replace').splitlines() if any(k in x for k in ('wasm_i32_add','export_add_chain','export_mix','export_ring','export_calls','igata_guest::leaf','igata_guest::f'))]
    return {'binary_sha256':sha(binary),'binary_bytes':binary.stat().st_size,'size_A_sha256':digest(sections),'readelf_sha256':digest(readelf),'nm_sha256':digest(nm),'objdump_sha256':digest(asm),
            'section_summary':sections.decode(errors='replace').splitlines()[1:],'named_symbol_observations':symbols[:64],
            'symbol_mapping_scope':'named observations only; inlined/mangled unresolved helpers not claimed absent'}
def build_arm(root,kind,arm,source,env,selected,round_):
    with tempfile.TemporaryDirectory(prefix='fresh-guest-target-',dir=root) as d:
        target=Path(d)/'target';assert not target.exists()
        cmd=['cargo','build','--locked','--offline','--release','-j1','--manifest-path',source/'Cargo.toml','--target-dir',target]
        fresh,stdout,stderr=measure(cmd,env)
        assert 'Compiling igata-guest' in stderr.decode(errors='replace')
        binary=target/'release/igata-guest';assert binary.is_file()
        section=section_data(binary)
        unchanged,_,_=measure(cmd,env);assert sha(binary)==section['binary_sha256']
        if not selected.exists():
            shutil.copy2(binary,selected);assert sha(selected)==section['binary_sha256']
        return {'kind':kind,'arm':arm,'round':round_,'fresh':fresh,'unchanged':unchanged,'source_lock_sha256':sha(source/'Cargo.lock'),'manifest_sha256':sha(source/'Cargo.toml'),'section':section,'fresh_target':True,'actual_root_compiled':True,'selected_binary_sha256':sha(selected)}
def external_legacy(base,input_wasm,expected,seed,root):
    # Exact original pinned C and JS algorithms, original normal seed sequence; raw C/V8/Wasmtime values/timing.
    exe=root/'native';build,_,_=measure(['cc','-std=c11','-O3',base/'scripts/compare.c','-o',exe])
    c=subprocess.check_output([exe,str(N),str(TOTAL)],text=True).splitlines()
    js=subprocess.check_output(['node',base/'scripts/compare.cjs',input_wasm,str(N),str(TOTAL)],text=True).splitlines()
    assert len(c)==len(js)==TOTAL*3
    engine=wasmtime.Engine();module=wasmtime.Module(engine,input_wasm.read_bytes());store=wasmtime.Store(engine)
    exports=wasmtime.Instance(store,module,[]).exports(store)
    records=[]
    for ci,case in enumerate(CASES['legacy']):
        fn=exports[case]
        for i in range(TOTAL):
            v=expected[(case,i)]
            cs=c[ci*TOTAL+i].split();j=js[ci*TOTAL+i].split()
            assert cs[0]==j[0]==case and int(cs[1])==int(j[1])==v
            arg=(i*2654435761)&0xffffffff
            start=time.perf_counter_ns();value=fn(store,arg,N);elapsed=time.perf_counter_ns()-start
            assert value&0xffffffff==v and elapsed>0 and int(cs[2])>0 and int(j[2])>0
            records.append({'case':case,'sample':i,'warmup':i<WARMUPS,'result':v,'native_c_ns':int(cs[2]),'v8_ns':int(j[2]),'wasmtime_ns':elapsed})
    return {'schedule_seed':seed,'input_sha256':sha(input_wasm),'native_c_build':build,'native_c_binary_sha256':sha(exe),'records':records}
def main():
    p=argparse.ArgumentParser()
    for k in ('base','materials','reference','candidate','scratch','out'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();out=a.out.resolve();scratch=a.scratch.resolve();out.mkdir(exist_ok=False);scratch.mkdir(exist_ok=False)
    env={**os.environ,'CARGO_NET_OFFLINE':'true','CARGO_INCREMENTAL':'0','CARGO_BUILD_JOBS':'1','CARGO_PROFILE_DEV_DEBUG':'0'}
    bins={'A':a.reference.resolve(),'B':a.candidate.resolve()};assert sha(bins['A'])!=sha(bins['B'])
    legacy_wat,legacy_runner=legacy_fixture(a.base)
    receipt=json.loads((a.materials/'synthetic-gr-receipt.json').read_text())
    assert digest(legacy_wat.encode())==receipt['legacy_wat_sha256'] and digest(legacy_runner.encode())==receipt['legacy_runner_sha256']
    fixtures={'legacy':(legacy_wat,legacy_runner),'helper-heavy':((a.materials/'helper-heavy.wat').read_text(),(a.materials/'helper-heavy.rs').read_text())}
    identity={k:sha(v) for k,v in bins.items()}
    put(out/'metadata.json',{'compiler_sha256':identity,'profiles':['balanced'],'samples':SAMPLES,'iterations':N,'seeds':SEEDS,'host_tools':{k:subprocess.check_output(v,text=True).splitlines()[0] for k,v in {'rustc':['rustc','--version'],'cargo':['cargo','--version'],'cc':['cc','--version'],'node':['node','--version'],'objdump':['objdump','--version'],'nm':['nm','--version'],'size':['size','--version'],'readelf':['readelf','--version']}.items()},'wasmtime':__import__('importlib.metadata',fromlist=['version']).version('wasmtime'),'timed':True,'candidate_adopted':False})
    structures=[];builds=[];runtime_pairs=[];external=[];startup={};boundary={}
    for kind,(wat,driver) in fixtures.items():
        root=scratch/kind;root.mkdir();src=root/'input.wasm';src.write_bytes(wasmtime.wat2wasm(wat))
        if kind=='legacy':assert sha(src)=='0105bd71653cbbd8c057087f6beca37e05ce1cf0a0e47db07aa972e0f3a31cae'
        generated={};states={};selected={}
        for arm,exe in bins.items():
            dest=root/arm;generated[arm]=dest
            cmd=[exe,'compile',src,'-o',dest,'--profile','balanced']
            subprocess.run([str(x) for x in cmd],check=True,timeout=120)
            states[arm]=tree(dest)
            subprocess.run([str(x) for x in cmd],check=True,timeout=120)
            assert tree(dest)==states[arm]
            selected[arm]=root/('selected-'+arm)
        norm=compare(generated['A'],generated['B'])
        assert norm['normalized_flat_sha256']==norm['reference_flat_sha256'] and norm['runtime_exact_after_helper_removal'] and norm['other_files_exact']
        # Both legacy and targeted dynamic-add actual output must contain a real helper call.
        if kind=='helper-heavy':assert norm['expanded_helper_calls']>0
        structure={'kind':kind,'input_wasm_sha256':sha(src),'input_bytes':src.stat().st_size,'driver_sha256':digest(driver.encode()),'normalized':norm,'same_arm_regeneration_identity':True,
                   'A_raw_tree_sha256':digest(json.dumps([[x[0],x[1],x[2]] for x in states['A']],sort_keys=True).encode()),
                   'B_raw_tree_sha256':digest(json.dumps([[x[0],x[1],x[2]] for x in states['B']],sort_keys=True).encode())}
        for arm,dest in generated.items():
            (dest/'src/main.rs').write_text(driver)
            subprocess.run(['cargo','generate-lockfile','--offline','--manifest-path',dest/'Cargo.toml'],env=env,check=True,timeout=60)
        assert sha(generated['A']/'Cargo.lock')==sha(generated['B']/'Cargo.lock')
        structure['guest_lock_sha256']=sha(generated['A']/'Cargo.lock');structures.append(structure)
        put(out/f'structure-{kind}.json',structure)
        for r in range(1,4):
            order=('A','B') if r%2 else ('B','A')
            for arm in order:builds.append(build_arm(root,kind,arm,generated[arm],env,selected[arm],r))
        put(out/f'builds-{kind}.json',[x for x in builds if x['kind']==kind])
        source_baseline={arm:sha(selected[arm]) for arm in selected}
        if kind=='helper-heavy':
            observed={}
            for arm,exe in selected.items():
                data=subprocess.check_output([exe,'boundaries'],timeout=120)
                observed[arm]=parse_boundaries(data)
            assert observed['A']==observed['B'];boundary[kind]={'rows':observed['A'],'raw_and_typed_checks_per_arm':144,'equal':True}
            put(out/'helper-boundaries.json',boundary[kind])
        canonical=None
        for seed in SEEDS:
            rng=random.Random(seed);blocks=[]
            orientation={kind_:rng.sample([False,False,True,True],4) for kind_ in ('A/A','A/B')}
            for r in range(4):
                choices=['A/A','A/B'];rng.shuffle(choices)
                for pair_kind in choices:
                    arms=['A0','A1'] if pair_kind=='A/A' else ['A','B']
                    if orientation[pair_kind][r]:arms.reverse()
                    blocks.append((r+1,pair_kind,arms))
            assert len(blocks)==8
            for round_,pair_kind,arms in blocks:
                members={}
                for arm in arms:
                    exe=selected['B' if arm=='B' else 'A'];m,o,_=measure([exe])
                    init,rows=parse_output(kind,o);assert o==canonical_runtime_stdout(init,rows);s=semantic(rows)
                    if canonical is None:canonical=s
                    assert s==canonical
                    members[arm]={'measure':m,'init_ns':init,'rows':rows}
                akey,bkey=('A0','A1') if pair_kind=='A/A' else ('A','B')
                am=summarize(members[akey]['rows']);bm=summarize(members[bkey]['rows'])
                runtime_pairs.append({'fixture':kind,'seed':seed,'round':round_,'pair_kind':pair_kind,'order':arms,'members':members,'p50_ratios':{c:bm[c]['p50']/am[c]['p50'] for c in CASES[kind]},'exact_semantic_trace_equal':True})
            if kind=='legacy':
                extroot=root/f'external-{seed}';extroot.mkdir()
                expected={(c,i):v for c,i,v,f in canonical}
                external.append(external_legacy(a.base,src,expected,seed,extroot))
        if kind=='legacy':
            # 101 fresh processes + 101 measured warm, separately timed whole process.
            for seed in SEEDS:
                rng=random.Random(seed)
                rec={arm:{'fresh_inner_ns':[],'fresh_process_ns':[],'warm_inner_ns':[]} for arm in selected}
                for i in range(SAMPLES):
                    order=['A','B'];rng.shuffle(order)
                    for arm in order:
                        m,o,_=measure([selected[arm],'init-only'])
                        rec[arm]['fresh_inner_ns'].extend(parse_init(o,1));rec[arm]['fresh_process_ns'].append(m['elapsed_ns'])
                order=['A','B'];rng.shuffle(order)
                for arm in order:
                    _,o,_=measure([selected[arm],'init-series'])
                    rec[arm]['warm_inner_ns']=parse_init(o,TOTAL)[WARMUPS:]
                startup[str(seed)]=rec
        assert all(sha(selected[arm])==source_baseline[arm] for arm in selected)
        put(out/f'pairs-{kind}.json',[x for x in runtime_pairs if x['fixture']==kind])
    put(out/'structures.json',structures);put(out/'builds.json',builds);put(out/'runtime-pairs.json',runtime_pairs);put(out/'external.json',external);put(out/'startup.json',startup)
    put(out/'completion.json',{'actual':True,'fixtures':list(fixtures),'fresh_builds':len(builds),'runtime_pairs':len(runtime_pairs),'external_series':len(external),'startup_windows':len(startup),'candidate_adopted':False,'timed':True,'p04_isolation_measured':False,
     'compiler_sha256':identity,'structures_sha256':sha(out/'structures.json'),'builds_sha256':sha(out/'builds.json'),'runtime_pairs_sha256':sha(out/'runtime-pairs.json'),'external_sha256':sha(out/'external.json'),'startup_sha256':sha(out/'startup.json')})
    print('actual legacy and finite add-heavy guest build/runtime observations, P04 isolation unmeasured, no adoption')
if __name__=='__main__':main()
