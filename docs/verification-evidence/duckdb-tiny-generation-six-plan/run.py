#!/usr/bin/env python3
"""Exact six tiny generation-only outcomes. No guest build or native run."""
import argparse,hashlib,importlib.util,json,os,pathlib,re,shutil,subprocess,sys,time
import gate
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[2]
SOURCE='a8850b26626e5afe6c6f59e39415cdbf00628122fe256cd08068c9a2e955f7f5'
def require(ok,reason):
    if not ok:raise ValueError(reason)
def digest(p):
    h=hashlib.sha256()
    with p.open('rb') as f:
        for block in iter(lambda:f.read(1024*1024),b''):h.update(block)
    return h.hexdigest()
def put(p,o):
    with p.open('x') as f:json.dump(o,f,sort_keys=True,indent=2);f.write('\n')
def compact(label,o):
    line=label+json.dumps(o,sort_keys=True,separators=(',',':'))
    require(len(line.encode())<=4096,'compact receipt bound');print(line,flush=True)
def global_oom():
    vals=[int(l.split()[1]) for l in pathlib.Path('/proc/vmstat').read_text().splitlines() if l.startswith('oom_kill ')]
    require(len(vals)==1 and vals[0]>=0,'system OOM counter');return vals[0]
def cgid():
    r=pathlib.Path('/sys/fs/cgroup').resolve()
    entries=[x[3:] for x in pathlib.Path('/proc/self/cgroup').read_text().splitlines() if x.startswith('0::')]
    require(len(entries)==1,'cgroup v2 identity')
    c=(r/entries[0].lstrip('/')).resolve(strict=True);require(c.is_relative_to(r),'cgroup path')
    s=c.stat();return s.st_dev,s.st_ino
def source_ok(source,pins):
    require(subprocess.check_output(['git','-C',source,'rev-parse','HEAD'],text=True).strip()==SOURCE,'pinned source revision')
    require(not subprocess.check_output(['git','-C',source,'status','--porcelain','--untracked-files=no'],text=True).strip(),'source changed')
    require(all(digest(source/n)==h for n,h in pins['source_files'].items()),'source pin changed')
def material_ok(pins):
    manifest=json.loads((HERE/'materials-sha256.json').read_text())
    names={'gate.py','run.py','test_materials.py','source-pins.json','README.md','workflow.yml','synthetic-receipt.json'}|{n+'.wat' for n in pins['wat_files']}
    require(set(manifest)==names and all(digest(HERE/n)==h for n,h in manifest.items()),'exact material key/hash')
    require(set(pins['wat_files'])=={'host4','host5','relocate','target','indirect'} and all(digest(HERE/(n+'.wat'))==h for n,h in pins['wat_files'].items()),'exact fixture hash')
    a=(HERE/'host5.wat').read_bytes();b=(HERE/'host4.wat').read_bytes()
    needle=b'(param i32 i32 i32 i32 i32)'
    require(a.count(needle)==1 and a.replace(needle,b'(param i32 i32 i32 i32)')==b,'sole arity mutation')
    prior=ROOT/'docs/verification-evidence/duckdb-tiny-localization-plan/fixture.wat'
    require(digest(prior)==pins['prior_failing_wat_sha256'],'historical failed WAT retained')
def inventory(guest,m,name):
    if not guest.exists():return 0,None,(),0
    require(guest.is_dir() and not guest.is_symlink(),'generated directory identity')
    rows=m.tree(guest);count=len(rows);total=sum((guest/n).stat().st_size for n in rows)
    require(count<=128 and total<=4*1024*1024,'generated source cap')
    require(not (guest/'.igata-writing').exists(),'private staging directory left')
    if not count:return 0,None,(),0
    require((guest/'.igata-generated').read_bytes()==b'1\n' and (guest/'Cargo.toml').is_file() and (guest/'src/lib.rs').is_file(),'committed generated tree')
    bindings=[];wrappers=0
    for n in rows:
        if n.endswith('.rs') and n.startswith('src/'):
            raw=(guest/n).read_text()
            wrappers+=len(re.findall(r'(?m)^\s*#\[allow\(non_snake_case\)\] pub fn export_[a-z0-9_]+\(',raw))
            bindings.extend((k,int(v)) for k,v in gate.WRAPPER.findall(raw))
    expected=gate.EXPECTED_BINDINGS.get(name,{})
    require(wrappers==len(bindings)==len(expected) and len(dict(bindings))==len(bindings) and dict(bindings)==expected,'exact generated export index bindings')
    return count,gate.sha(json.dumps(rows,sort_keys=True,separators=(',',':')).encode()),gate.EXPECTED.get(name,()),total
def build_failure_class(raw):
    # Diagnostic only. Return a fixed enum; never include a raw line or token.
    if type(raw) is not bytes or len(raw)>2*1024*1024:return 'diagnostic_bound_unaccepted'
    try:text=raw.decode('utf-8','strict')
    except UnicodeDecodeError:return 'diagnostic_decode_unaccepted'
    if re.search(r"(?im)^(?:.*(?:collect2|cc|clang): (?:fatal )?error: (?:cannot find|cannot execute) [`'‘](?:ld|mold)[`'’]|error: linker [`'‘]mold[`'’] not found)\s*$",text):return 'linker_missing_marker'
    if re.search(r"(?m)^error: linking with [`'‘][^\r\n]+[`'’] failed: exit status: [0-9]+\s*$",text):return 'linker_failure_marker'
    if re.search(r"(?m)^error: no matching package named [^\r\n]+ found\s*$",text):return 'offline_resolution_marker'
    return 'compiler_build_unclassified'
def main():
    p=argparse.ArgumentParser()
    for n in ('source','work','out'):p.add_argument('--'+n,type=pathlib.Path,required=True)
    a=p.parse_args();source=a.source.resolve(strict=True);work=a.work.resolve();out=a.out.resolve()
    require(not work.exists() and not out.exists(),'fresh isolated generation/receipt directories');work.mkdir();out.mkdir()
    private=work/'private';private.mkdir();state={'status':'unaccepted','rows':[],'native_test_executed':False,'official_giant_cause_known':False,'production_changed':False};stage='materials'
    try:
        pins=json.loads((HERE/'source-pins.json').read_text());require(pins['compiler_revision']==SOURCE,'compiler pin')
        material_ok(pins);source_ok(source,pins)
        pre=source/'scripts/workloads/duckdb-shard-preflight.py'
        spec=importlib.util.spec_from_file_location('pinned_preflight',pre);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
        require(m.MIN_DISK==20*1024**3 and m.MIN_MEM_KIB==4*1024**2 and m.CAP==2*1024**3 and m.PIN_RUST_COMMIT=='20ddd01716a87c0fcf06ae4752d85a4abc15bcdf','unchanged pinned guards')
        stage='toolchain-mold'
        mold=subprocess.check_output(['mold','--version'],text=True).strip()
        require(mold.startswith(pins['historical_mold_version']) and pathlib.Path('/usr/bin/time').is_file(),'pinned historical compiler linker/time')
        rust=subprocess.check_output(['rustc','-Vv'],text=True);require('commit-hash: 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf' in rust and 'host: x86_64-unknown-linux-gnu' in rust and 'release: 1.100.1' in rust,'pinned rustc')
        compiler=source/'target/release/igata';require(not (source/'target').exists(),'fresh compiler target')
        env=m.actual_env();start_mem=m.memory()['events'];start_global=global_oom();start_cgroup=cgid();deadline=time.monotonic()+780
        def resource():
            now=m.memory();require(shutil.disk_usage(work).free>=m.MIN_DISK and now['host_kib']['MemAvailable']>=m.MIN_MEM_KIB and global_oom()==start_global and cgid()==start_cgroup and all(now['events'][k]==start_mem[k] for k in ('oom','oom_kill')) and time.monotonic()<=deadline,'disk/RAM/OOM/time guard')
        def step(name,cmd,watch,cap,budget):
            nonlocal stage
            stage=name;resource()
            ret=m.guarded(cmd,source,env,private,name,watch,budget=budget,cap=cap)
            d={'stage':name,'exit':ret['exit'],'guard_clear':ret['reason'] is None,'watched_bytes_final':ret['watched_bytes_final'],'stdout_sha256':ret['logs'].get(name+'.stdout.log'),'stderr_sha256':ret['logs'].get(name+'.stderr.log')}
            put(out/(name+'.process.json'),d);compact('IGATA_DUCKDB_GENERATION_STEP ',d)
            resource();return ret
        stage='compiler-build'
        ret=step(stage,['cargo','build','--locked','--offline','--release','-j1','--bin','igata'],source/'target',m.CAP,600)
        if ret['reason'] is not None or ret['exit']!=0:
            er=private/(stage+'.stderr.log')
            cls='missing_private_diagnostic'
            if er.is_file() and not er.is_symlink():
                require(digest(er)==ret['logs'][stage+'.stderr.log'],'compiler stderr identity')
                cls=build_failure_class(er.read_bytes()) if er.stat().st_size<=2*1024*1024 else 'diagnostic_bound_unaccepted'
            state['compiler_failure_observation']={'classification':cls,'stderr_sha256':ret['logs'].get(stage+'.stderr.log')}
            compact('IGATA_DUCKDB_GENERATION_BUILD_DIAGNOSTIC ',state['compiler_failure_observation'])
        require(ret['reason'] is None and ret['exit']==0 and compiler.is_file() and not compiler.is_symlink() and os.access(compiler,os.X_OK),'fresh compiler build')
        binary_sha=digest(compiler);state['compiler_sha256']=binary_sha
        require((source/'Cargo.lock').is_file() and digest(source/'Cargo.lock')==pins['source_files']['Cargo.lock'],'compiler lock mutated')
        compact('IGATA_DUCKDB_GENERATION_COMPILER ',{'compiler_sha256':binary_sha,'compiler_bytes':compiler.stat().st_size,'source_revision':SOURCE,'cargo_lock_sha256':pins['source_files']['Cargo.lock']})
        for name in gate.CASES:
            stage=name+'-prepare';case=work/name;case.mkdir();guest=case/'guest'
            wat=source/'scripts/workloads/duckdb-constructor-host.wat' if name=='original' else HERE/(name+'.wat')
            watsha=pins['historical_original_valid_wat_sha256'] if name=='original' else pins['wat_files'][name]
            require(digest(wat)==watsha and digest(compiler)==binary_sha,'fresh input/binary identity')
            ret=step(name,[str(compiler),'compile',str(wat),'-o',str(guest),'--split-crates','2'],case,8*1024*1024,30)
            stage=name+'-strict-generation'
            paths=[private/(name+'.'+k+'.log') for k in ('stdout','stderr')]
            require(all(p.is_file() and not p.is_symlink() and p.stat().st_size<=65536 for p in paths),'private diagnostic bytes')
            stdout,stderr=(p.read_bytes() for p in paths)
            require(gate.sha(stdout)==ret['logs'][name+'.stdout.log'] and gate.sha(stderr)==ret['logs'][name+'.stderr.log'],'raw receipt identity')
            count,treesha,exports,total=inventory(guest,m,name)
            row=gate.receipt(name,watsha,ret['exit'],ret['reason'] is None,stdout,stderr,count,treesha,exports,total)
            require(digest(compiler)==binary_sha and digest(wat)==watsha,'input/binary changed during generation')
            state['rows'].append(row);put(out/(name+'.receipt.json'),row);compact('IGATA_DUCKDB_GENERATION_CASE ',row)
        stage='final';resource();source_ok(source,pins);material_ok(pins);require(digest(compiler)==binary_sha,'final binary identity')
        state.update(gate.aggregate(state['rows']))
    except Exception as exc:
        state['failure']={'stage':stage,'class':type(exc).__name__ if type(exc).__name__ in ('ValueError','AssertionError','RuntimeError','OSError','FileNotFoundError','JSONDecodeError','CalledProcessError','UnicodeError','UnicodeDecodeError') else 'other'}
        compact('IGATA_DUCKDB_GENERATION_FAILURE ',state['failure'])
    put(out/'completion.json',state)
    if state['status']!='generation_only_exact_six_complete':return 1
    compact('IGATA_DUCKDB_GENERATION_COMPLETE ',{'status':state['status'],'valid':5,'intended_validation_rejection':1,'completion_sha256':digest(out/'completion.json'),'native_test_executed':False,'official_giant_cause_known':False})
    return 0
if __name__=='__main__':raise SystemExit(main())
