#!/usr/bin/env python3
"""Same-job tiny Result controls before the single official attempt."""
import hashlib,json,os,sys,shutil
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
QUALIFIED=ROOT/'docs/verification-evidence/duckdb-site31-tiny-qualification-v2-plan'
sys.path.insert(0,str(QUALIFIED))
import site31_gate as gate
import site31_render as render
TEST='site31-companion'
CAP=128*1024**2
def require(ok,reason):
    if not ok:raise ValueError(reason)
def digest(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def emit(tag,row):
    line='IGATA_DUCKDB_GIANT_SITE31_TINY_'+tag+' '+json.dumps(row,sort_keys=True,separators=(',',':'))
    require(len(line.encode())+1<=4096,'tiny_compact_bound')
    print(line,flush=True)
def bounded(path,cap):
    require(path.is_file() and not path.is_symlink() and path.stat().st_size<=cap,'tiny_private_bound')
    raw=path.read_bytes();require(len(raw)<=cap,'tiny_private_bound')
    return raw
def run(m,source,work,compiler,env,buildenv,old,metadata_graph,profile_gate,mold,system_oom,remaining):
    import tiny_probe
    require(old['tiny']['oracle']['passed']==8 and old['tiny']['oracle']['failed']==old['tiny']['oracle']['ignored']==0 and old['tiny_execution_observation']['accepted'] is True
            and old['same_helper_tiny']['status']=='actual_same_helper_tiny_parity_pass'
            and old['same_helper_tiny']['staged_positive']==1 and old['same_helper_tiny']['intended_mutants']==3
            and digest(compiler)==old['compiler_sha256'],'prior_tiny_hard_gate')
    require(Path(gate.__file__).resolve()==QUALIFIED/'site31_gate.py' and Path(render.__file__).resolve()==QUALIFIED/'site31_render.py','exact_v2_modules')
    fixture=source/'tests/guests/control.wat'
    require(digest(fixture)=='ff4d207fff9b76dbc7b9986f4ce44e368a2d527f65ad12cbd5958a56396dcd47','exact_v2_control_fixture')
    work.mkdir();private=work/'private';private.mkdir();case=work/'case';case.mkdir();guest=case/'guest';target=case/'target'
    events=m.memory()['events'];steps=[]
    def resource():
        stats=m.memory()
        require(shutil.disk_usage(work).free>=m.MIN_DISK and stats['host_kib']['MemAvailable']>=m.MIN_MEM_KIB and tiny_probe.global_oom()==system_oom
                and all(stats['events'][k]==events[k] for k in ('oom','oom_kill')),'tiny_same_job_resources')
        require(m.tree_bytes(case)<=CAP,'companion_work_cap')
    def step(name,argv,watch,budget,runenv=env,expected=0,cwd=source):
        resource()
        require(remaining()>=min(240,budget)+180,'remaining_companion_budget_refused')
        r=m.guarded(argv,cwd,runenv,private,name,watch,budget=min(240,budget),cap=CAP)
        row={'stage':name,'exit':r['exit'],'expected_exit':expected,'guard_clear':r['reason'] is None,
             'stdout_sha256':r['logs'].get(name+'.stdout.log'),'stderr_sha256':r['logs'].get(name+'.stderr.log'),'watched_bytes_final':r['watched_bytes_final']}
        steps.append(row);emit('STEP',row);require(row['exit']==expected and row['guard_clear'],'tiny_companion_child')
        resource()
    step('companion-generate',[str(compiler),'compile',str(fixture),'-o',str(guest),'--split-crates','2'],case,120)
    tests=guest/'tests';tests.mkdir()
    code=render.render((QUALIFIED/'fixture-plain.rs').read_bytes(),(QUALIFIED/'site31-helper.rs').read_bytes())
    (tests/(TEST+'.rs')).write_bytes(code)
    step('companion-lock',['cargo','generate-lockfile','--offline','--manifest-path',str(guest/'Cargo.toml')],guest,60)
    step('companion-metadata',['cargo','metadata','--locked','--offline','--format-version','1','--manifest-path',str(guest/'Cargo.toml')],guest,60)
    ids=metadata_graph(private/'companion-metadata.stdout.log',guest,2);m.group_inventory(guest,count=2);tree=m.tree(guest)
    script=source/'scripts/workloads/duckdb-constructor-check.py'
    step('companion-build',[sys.executable,str(script),'--work',str(case),'--test-name',TEST,'--required-case','site31_bulk_empty','--min-passed','1','--stage','build','--mold-single-thread','--large-code-model'],target,240,buildenv)
    br=json.loads(bounded(case/'diagnostics/build.json',2*1024**2));rel=gate.build_receipt(br,m.FLAGS,mold)
    profile=profile_gate(case/'diagnostics/cargo-build.jsonl',target,ids,TEST)
    from observed_execute import elf_x64
    reported=case/rel;require(reported.is_file() and not reported.is_symlink() and reported.resolve(strict=True)==reported,'reported_binary_path')
    binary=reported.resolve(strict=True);bs=digest(binary)
    gate.binary_identity(br,profile,bs,binary.stat().st_size)
    require(binary.is_relative_to(target.resolve()) and elf_x64(binary) and m.tree(guest)==tree,'tiny_binary_identity')
    emit('BUILD_IDENTITY',{'status':'companion_build_identity_pass','binary_sha256':bs,'binary_bytes':binary.stat().st_size,'cargo_build_jsonl_sha256':digest(case/'diagnostics/cargo-build.jsonl'),'historical_build_receipt_sha256':digest(case/'diagnostics/build.json')})
    step('companion-list',[str(binary),'--list'],target,45,buildenv,cwd=guest)
    require(bounded(private/'companion-list.stderr.log',8192)==b'','tiny_list_stderr')
    inv=gate.inventory(bounded(private/'companion-list.stdout.log',8192),0)
    rows=[]
    for name,(_,_,_,expected) in gate.CASES.items():
        require(digest(binary)==bs and m.tree(guest)==tree,'before_selected_identity')
        marker=private/(name+'.marker')
        with marker.open('xb'):pass
        step(name,[str(binary),'--exact',name,'--test-threads=1','--nocapture'],target,45,{**buildenv,'IGATA_DUCKDB_SITE31_FILE':str(marker)},expected,cwd=guest)
        row=gate.selected(name,expected,bounded(private/(name+'.stdout.log'),8192),bounded(private/(name+'.stderr.log'),8192),bounded(marker,1024),bs)
        require(digest(binary)==bs and m.tree(guest)==tree,'after_selected_identity')
        emit('RESULT',row);rows.append(row)
    require([x['case'] for x in rows]==list(gate.CASES) and all(x['binary_sha256']==bs for x in rows),'complete_companion')
    require(digest(compiler)==old['compiler_sha256'],'same_tiny_compiler')
    resource()
    return {'status':'actual_site31_same_helper_tiny_pass','actual_cases':3,'ordinary_positive':1,'intended_false_empty_result_controls':2,'compiler_sha256':old['compiler_sha256'],'binary_sha256':bs,
            'helper_sha256':render.HELPER_SHA,'plain_sha256':render.PLAIN_SHA,'generated_sha256':render.GENERATED_SHA,
            'inventory':inv,'steps':steps,'rows':rows,'guest_tree_digest':gate.sha(json.dumps(tree,sort_keys=True,separators=(',',':')).encode())}
