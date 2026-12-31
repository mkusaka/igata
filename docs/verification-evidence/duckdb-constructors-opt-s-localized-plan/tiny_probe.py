#!/usr/bin/env python3
"""Exact same-helper tiny fixture gate before the single official giant attempt."""
import hashlib,importlib.util,json,os,shutil,subprocess,sys
from pathlib import Path
import instrument,localization_gate as gate
ROOT=Path(__file__).resolve().parents[3]
PLAN=ROOT/'docs/verification-evidence/duckdb-tiny-localization-plan'
MATERIAL=Path(__file__).resolve().parent
TEST='duckdb-staged-fixture'
def require(ok,why):
    if not ok:raise ValueError(why)
def digest(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def emit(tag,row):
    line=json.dumps(row,sort_keys=True,separators=(',',':'));require(len(line.encode())<=4096,'tiny marker compact bound')
    print('IGATA_DUCKDB_GIANT_DIAG_'+tag+' '+line,flush=True)
def put(path,value):
    with path.open('x') as f:json.dump(value,f,sort_keys=True,indent=2);f.write('\n')
def global_oom():
    rows=[int(l.split()[1]) for l in Path('/proc/vmstat').read_text().splitlines() if l.startswith('oom_kill ')]
    require(len(rows)==1 and rows[0]>=0,'system oom counter');return rows[0]
def run(m,source,work,compiler,base_env,buildenv,original,tiny_profile_gate,metadata_graph,old_mold):
    outcome=original['tiny']['oracle']
    require(outcome['passed']==8 and outcome['failed']==outcome['ignored']==0 and original['tiny_execution_observation']['accepted'] is True and digest(compiler)==original['compiler_sha256'],'fresh original tiny eight gate')
    old_receipt=ROOT/'docs/verification-evidence/duckdb-tiny-staged-localization-actual-success.json'
    require(digest(old_receipt)=='3ed286de876aeb411ec4a52cf2277570c8d61522d7e0c60d63b51bd3c4027b51','prior actual tiny parity receipt')
    prior=json.loads(old_receipt.read_text());require(prior['run_id']==53051280940 and prior['terminal']=='success','prior staged actual tiny parity')
    fixture=PLAN/'fixture.wat';plain=PLAN/'fixture-plain.rs'
    require(digest(fixture)=='e0a3e0b540bcc535223a3485b12c684c148ba8dd9452fca4acf246c5f959a3b2','exact corrected WAT')
    generated=instrument.render_tiny(plain.read_bytes())
    require(gate.sha(generated)=='a7eaae50994dc3f44b4c1003e0072203c8f053bb2a45ca56630e3f07075a0b00','tiny instrument bytes')
    work.mkdir();private=work/'private';private.mkdir()
    case=work/'case';case.mkdir();guest=case/'guest';target=case/'target'
    oom=global_oom();events=m.memory()['events'];steps=[];results=[]
    def resource():
        stats=m.memory();require(shutil.disk_usage(work).free>=m.MIN_DISK and stats['host_kib']['MemAvailable']>=m.MIN_MEM_KIB and global_oom()==oom and all(stats['events'][k]==events[k] for k in ('oom','oom_kill')),'same global/child resources')
    def step(name,argv,cwd,watch,budget,env,expected=0):
        resource()
        r=m.guarded(argv,cwd,env,private,name,watch,budget=budget,cap=m.CAP)
        rec={'name':name,'exit':r['exit'],'expected_exit':expected,'guard_clear':r['reason'] is None,'watched_bytes_final':r['watched_bytes_final'],'stdout_sha256':r['logs'].get(name+'.stdout.log'),'stderr_sha256':r['logs'].get(name+'.stderr.log')}
        steps.append(rec);emit('TINY_STEP',rec)
        require(rec['guard_clear'] and rec['exit']==expected,'same helper tiny child result')
        resource()
        return (private/(name+'.stdout.log')).read_bytes(),(private/(name+'.stderr.log')).read_bytes()
    step('generate',[str(compiler),'compile',str(fixture),'-o',str(guest),'--split-crates','2'],source,case,120,base_env)
    tests=guest/'tests';tests.mkdir()
    for name in ('duckdb-init-host.rs','duckdb-loader-host.rs','duckdb-table-fixture.rs'):shutil.copyfile(source/'scripts/workloads'/name,tests/name)
    (tests/(TEST+'.rs')).write_bytes(generated)
    wrappers=[line for f in sorted((guest/'src').rglob('*.rs')) for line in f.read_text().splitlines() if 'pub fn export_slot_target(' in line]
    require(len(wrappers)==1 and 'self.execute(5,&[])' in wrappers[0],'same WAT function export binding')
    step('lock',['cargo','generate-lockfile','--offline','--manifest-path',str(guest/'Cargo.toml')],source,guest,60,base_env)
    step('metadata',['cargo','metadata','--locked','--offline','--format-version','1','--manifest-path',str(guest/'Cargo.toml')],source,guest,60,base_env)
    ids=metadata_graph(private/'metadata.stdout.log',guest,2);m.group_inventory(guest,count=2);tree=m.tree(guest)
    script=source/'scripts/workloads/duckdb-constructor-check.py'
    step('build',[sys.executable,str(script),'--work',str(case),'--test-name',TEST,'--required-case','staged_positive','--min-passed','1','--stage','build','--mold-single-thread','--large-code-model'],source,target,240,buildenv)
    br=json.loads((case/'diagnostics/build.json').read_text())
    require(br['exit']==0 and br['mold_comment_observed'] is True and br['link']['code_model']=='large' and br['link']['rustflags']==m.FLAGS and br['link']['mold_version'].startswith(old_mold),'same fresh tiny link')
    profile=tiny_profile_gate(case/'diagnostics/cargo-build.jsonl',target,ids,TEST)
    from observed_execute import elf_x64
    binary=(case/br['test_executable']).resolve(strict=True);bs=digest(binary)
    require(binary.is_relative_to(target.resolve()) and not binary.is_symlink() and elf_x64(binary) and bs==br['test_binary_sha256']==profile['test_binary_sha256'] and binary.stat().st_size==profile['test_binary_bytes'] and len(profile['libraries'])==4,'same helper tiny exact binary')
    require(m.tree(guest)==tree,'tiny before marker parity tree')
    out,err=step('list',[str(binary),'--list'],guest,target,45,buildenv);require(not err,'inventory stderr')
    oldgate=importlib.util.spec_from_file_location('prior_tiny_gate',PLAN/'gate.py')
    oldmod=importlib.util.module_from_spec(oldgate);oldgate.loader.exec_module(oldmod);inventory=oldmod.inventory(out,0)
    for name,(bad,phase) in gate.TINY_CASES.items():
        marker=private/(name+'.marker')
        with marker.open('xb'):pass
        require(digest(binary)==bs,'tiny binary changed before')
        code=101 if bad else 0
        st,er=step(name,[str(binary),'--exact',name,'--test-threads=1','--nocapture'],guest,target,45,{**buildenv,'IGATA_DUCKDB_STAGE_FILE':str(marker)},code)
        require(marker.is_file() and not marker.is_symlink() and marker.stat().st_size<=8192,'tiny private marker shape')
        row=gate.tiny_selected(name,code,st,er,marker.read_bytes(),bs)
        require(m.tree(guest)==tree and digest(binary)==bs,'tiny source/binary unchanged after marker')
        results.append(row)
        d=row['diagnostic'];emit('TINY_CASE',{'case':name,'exit':code,'binary_sha256':bs,'marker_status':d['marker_status'],'last_phase':d['last_phase'],'failure':d.get('failure'),'site_counts':d['site_counts'],'marker_sha256':d['marker_sha256'],'stdout_sha256':row['stdout_sha256'],'stderr_sha256':row['stderr_sha256']})
    require([r['case'] for r in results]==list(gate.TINY_CASES) and all(r['binary_sha256']==bs for r in results),'whole same-helper tiny gate')
    resource()
    return {'status':'actual_same_helper_tiny_parity_pass','original_tiny_exact_cases':8,'staged_positive':1,'intended_mutants':3,'binary_sha256':bs,'source_sha256':gate.sha(generated),'inventory':inventory,'steps':steps,'results':results,'guest_tree_digest':gate.sha(json.dumps(tree,sort_keys=True,separators=(',',':')).encode())}
