#!/usr/bin/env python3
"""One isolated benign default/mock/default composition observation."""
import argparse, hashlib, json, os, re, stat, subprocess, sys, tomllib
from pathlib import Path
from contract import need,sha,parse_json,source_identity,generated_shape,metadata_gate,build_gate,outcome,self_test
from guard import Guard,Stop,self_test as guard_self_test
ROOT=Path(__file__).resolve().parent
BASE='af688a86bf068228ca3f8f67964dd4960b46beb182f14a1a9104a70a493ab04d'
TREE='d5463ef4caab5bd38347c22689986a6545e3515436105549ca8eaffc3c632f18'
RUST='rustc 1.101.0 (4fe83d837 2026-12-22)'
CARGO='cargo 1.101.0 (6b5fa4792 2026-12-16)'
RUST_COMMIT='4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25'
MOLD='mold 3.1.0 (8293c8b8f50c0fddb35cfb02ec1af445732841c0; compatible with GNU ld)'
MOLD_URL='https://github.com/rui314/mold/releases/download/v3.1.0/mold-3.1.0-x86_64-linux.tar.gz'
MOLD_ASSET_SHA='9254744b9abdc64614d3a1fdd9b651344f5e41d2519e1a17dc41ff65a37bd76d'
MOLD_SHA='552ce17739dc46c89f092a37b61bd38caa98305d80b3abdd8a0fde6aef58b5cc'
CORE={'README.md','mock-host.wat','consumer-main.rs.in','contract.py','guard.py','run.py','source-pins.json','source-review.json','synthetic-plan.json'}
MAX_RECEIPT=2*1024**2

def digest_file(p):
    need(p.is_file() and not p.is_symlink() and p.resolve()==p.absolute(),'file_identity')
    with p.open('rb') as f:
        return hashlib.file_digest(f,'sha256').hexdigest()
def read_pinned(base,relative,s,n=None):
    p=base/relative
    need(not Path(relative).is_absolute() and '..' not in Path(relative).parts and
         p.is_file() and not p.is_symlink() and p.resolve()==p.absolute() and p.stat().st_size<2*1024**2,'pinned_file')
    b=p.read_bytes()
    need(sha(b)==s and (n is None or len(b)==n),'pinned_bytes')
    return b
def read_json(p):
    need(p.is_file() and not p.is_symlink() and p.resolve()==p.absolute() and p.stat().st_size<2*1024**2,'json_file')
    return parse_json(p.read_bytes())
def git(base,*argv):
    return subprocess.check_output(['git','-C',str(base),*argv],stderr=subprocess.PIPE,timeout=10).decode().strip()
def base_identity(base):
    need(git(base,'rev-parse','HEAD')==BASE and git(base,'rev-parse','HEAD^{tree}')==TREE and
         not git(base,'status','--porcelain=v1','--untracked-files=all'),'base_identity')
def preflight(base):
    need(__debug__,'synthetic_assertions_disabled')
    base_identity(base)
    core=read_json(ROOT/'material-core.json');manifest=read_json(ROOT/'materials-sha256.json')
    need(type(core) is dict and set(core)==CORE and type(manifest) is dict and
         set(manifest)==CORE|{'material-core.json','workflow.yml'} and all(manifest[k]==core[k] for k in CORE),'material_inventory')
    need({p.name for p in ROOT.iterdir()}==set(manifest)|{'materials-sha256.json'},'material_tree')
    need(all(type(h) is str and re.fullmatch(r'[0-9a-f]{64}',h) for h in manifest.values()),'material_hash_shape')
    for p,h in manifest.items():
        read_pinned(ROOT,p,h)
    pins=read_json(ROOT/'source-pins.json')
    expected={'src/driver.in','src/runtime.rs','src/wasi.rs','tests/wasi.rs','src/lower.rs','src/lib.rs',
              'src/core_import.in','src/threads.rs','Cargo.lock','Cargo.toml','.cargo/config.toml','src/main.rs'}
    need(type(pins) is list and len(pins)==len(expected) and {x['path'] for x in pins}==expected,'source_pin_inventory')
    for row in pins:
        need(set(row)=={'path','sha256','bytes'},'source_pin_shape')
        read_pinned(base,row['path'],row['sha256'],row['bytes'])
    wat=(ROOT/'mock-host.wat').read_bytes();consumer=(ROOT/'consumer-main.rs.in').read_bytes()
    source_identity(wat,consumer)
    observed={**self_test(),**guard_self_test(),**driver_self_test(wat,consumer)}
    need(observed=={'synthetic_accepts':4,'synthetic_refusals':26,'actual_calls':0,'compiler_invocations':0,
                    'guard_accepts':1,'guard_refusals':14,'driver_accepts':1,'driver_refusals':6},'synthetic_gate')
    need(read_json(ROOT/'synthetic-plan.json')=={'status':'source_only_expected_controls_not_executed','expected':observed},
         'synthetic_plan_identity')
    return wat,consumer,observed
def compact(tag,obj):
    data=json.dumps(obj,sort_keys=True,separators=(',',':'))
    need(len(data.encode())<=4096,'compact_size')
    print('IGATA_WASI_MOCK_'+tag+' '+data,flush=True)
def seal(out,name,doc):
    data=(json.dumps(doc,sort_keys=True,indent=2)+'\n').encode()
    need(len(data)+sum(p.stat().st_size for p in out.iterdir() if p.is_file())<=MAX_RECEIPT,'receipt_cap')
    with (out/name).open('xb') as f:f.write(data)
def snapshot(root):
    need(root.is_dir() and not root.is_symlink() and root.resolve()==root.absolute(),'guest_root')
    files={};info=[];total=0
    for p in sorted(root.rglob('*')):
        rel=p.relative_to(root).as_posix();st=p.lstat()
        need(not p.is_symlink() and p.resolve()==p.absolute(),'guest_symlink')
        if stat.S_ISDIR(st.st_mode):
            info.append([rel,'dir',stat.S_IMODE(st.st_mode),None,None])
        else:
            need(stat.S_ISREG(st.st_mode) and st.st_nlink==1 and st.st_size<=4*1024**2,'guest_regular')
            b=p.read_bytes();again=p.lstat()
            need((st.st_dev,st.st_ino,st.st_size,st.st_mode,st.st_mtime_ns)==
                 (again.st_dev,again.st_ino,again.st_size,again.st_mode,again.st_mtime_ns) and len(b)==st.st_size,'guest_file_stability')
            total+=len(b)
            need(total<=16*1024**2,'guest_bytes')
            files[rel]=b;info.append([rel,'file',stat.S_IMODE(st.st_mode),len(b),sha(b)])
        need(len(info)<=128,'guest_path_count')
    return files,info
def manifest_digest(info):
    return sha(json.dumps(info,separators=(',',':')).encode())
def compiler_artifact(raw,exe):
    hits=[]
    for line in raw.splitlines():
        o=parse_json(line)
        if type(o) is dict and o.get('reason')=='compiler-artifact' and o.get('target',{}).get('kind')==['bin'] and o.get('target',{}).get('name')=='igata':
            hits.append(o)
    need(len(hits)==1,'compiler_artifact_count')
    h=hits[0]
    need(h.get('target',{}).get('kind')==['bin'] and h.get('target',{}).get('name')=='igata' and
         h.get('fresh') is False and h.get('executable')==str(exe),'compiler_artifact_identity')
def driver_self_test(wat,consumer):
    exe='/synthetic/compiler/release/igata'
    row={'reason':'compiler-artifact','fresh':False,'executable':exe,'target':{'kind':['bin'],'name':'igata'}}
    enc=lambda v:json.dumps(v).encode()
    compiler_artifact(enc(row),exe)
    n=0
    def no(fn):
        nonlocal n
        try:fn()
        except (ValueError,TypeError,KeyError):n+=1
        else:raise AssertionError('driver_adverse_control_accepted')
    for mutant in ({**row,'fresh':True},{**row,'executable':'/synthetic/other'},{**row,'target':{'kind':['bin'],'name':'other'}}):
        no(lambda:compiler_artifact(enc(mutant),exe))
    no(lambda:compiler_artifact(enc(row)+b'\n'+enc(row),exe))
    no(lambda:source_identity(b'x'+wat[1:],consumer))
    no(lambda:source_identity(wat,b'x'+consumer[1:]))
    return {'driver_accepts':1,'driver_refusals':n}
def make_env(owned):
    return {**os.environ,'CARGO_HOME':str(owned/'cargo-home'),'RUSTUP_HOME':str(owned/'rustup'),
         'RUSTUP_TOOLCHAIN':'1.101.0','CARGO_INCREMENTAL':'0','CARGO_BUILD_JOBS':'1','CARGO_NET_OFFLINE':'false',
         'RUSTFLAGS':'-C link-arg=-fuse-ld=mold','PYTHONDONTWRITEBYTECODE':'1','NO_COLOR':'1',
         'TERM':'dumb','CARGO_TERM_COLOR':'never','TMPDIR':str(owned/'tmp'),'TMP':str(owned/'tmp'),'TEMP':str(owned/'tmp')}

def actual(base,owned,out,wat,consumer):
    g=None
    record={'status':'not_verified','base':BASE,'tree':TREE,'scope':'one valid fixed two-import WAT, three fresh instances and exactly six ordinary calls',
            'candidate_adopted':False,'runtime_or_formal_proof_claim':False,'stages':[]}
    try:
        g=Guard(owned);env=make_env(owned)
        def step(name,argv,cwd,budget):
            code,stdout,stderr=g.child(name,argv,cwd,env,budget)
            row=dict(g.last);record['stages'].append(row)
            compact('STEP',row)
            need(code==0,'child_exit')
            return stdout,stderr
        step('install-rust',['rustup','toolchain','install','1.101.0','--profile','minimal','--no-self-update'],base,240)
        a,b=step('rust-version',['rustc','--version'],base,30)
        need(a.decode().strip()==RUST and b==b'','rust_version')
        a,b=step('cargo-version',['cargo','--version'],base,30)
        need(a.decode().strip()==CARGO and b==b'','cargo_version')
        a,b=step('rust-verbose',['rustc','-Vv'],base,30)
        need('commit-hash: '+RUST_COMMIT in a.decode().splitlines() and 'host: x86_64-unknown-linux-gnu' in a.decode().splitlines() and b==b'','rust_commit')
        archive=owned/'mold.tar.gz';moldroot=owned/'mold';moldroot.mkdir()
        step('fetch-mold',['curl','--silent','--show-error','--fail','--location','--proto','=https','--tlsv1.2','--output',archive,MOLD_URL],base,180)
        need(digest_file(archive)==MOLD_ASSET_SHA,'mold_asset')
        step('extract-mold',['tar','-xzf',archive,'-C',moldroot],base,45)
        mold=moldroot/'mold-3.1.0-x86_64-linux/bin/mold'
        need(digest_file(mold)==MOLD_SHA,'mold_binary')
        a,b=step('mold-version',[mold,'--version'],base,30)
        need(a.decode().strip()==MOLD and b==b'','mold_version')
        env['PATH']=str(mold.parent)+os.pathsep+env['PATH']
        step('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],base,180)
        env['CARGO_NET_OFFLINE']='true'
        target=owned/'target-compiler';compiler=target/'release/igata'
        need(not target.exists(),'fresh_compiler_target')
        a,b=step('build-compiler',['cargo','build','--locked','--offline','--release','--bin','igata','-j1','--target-dir',target,'--message-format=json'],base,480)
        compiler_artifact(a,compiler);record['compiler_sha256']=digest_file(compiler)
        base_identity(base)
        input_file=owned/'mock-host.wat'
        with input_file.open('xb') as f:f.write(wat)
        guest=owned/'guest'
        need(not guest.exists() and digest_file(input_file)==sha(wat),'fresh_generation_input')
        a,b=step('generate',[compiler,'compile',input_file,'-o',guest,'--jobs','1','--split-crates','1','--profile','balanced','--debug-map'],base,90)
        need(a==b==b'','unexpected_generation_output')
        need(digest_file(compiler)==record['compiler_sha256'] and digest_file(input_file)==sha(wat),'compiler_input_after')
        original,tree=snapshot(guest)
        record['generated_shape']=generated_shape(original);record['generated_tree_sha256']=manifest_digest(tree)
        record['generated_file_count']=len(original);record['wat_sha256']=sha(wat);record['consumer_sha256']=sha(consumer)
        # Only the exact ordinary consumer is added to the generated artifact.
        main=guest/'src/main.rs'
        with main.open('xb') as f:f.write(consumer)
        step('guest-lock',['cargo','generate-lockfile','--offline'],guest,30)
        lock=guest/'Cargo.lock';record['guest_lock_sha256']=digest_file(lock)
        lockdoc=tomllib.loads(lock.read_text())
        need(lockdoc=={'version':4,'package':[{'name':'igata-guest','version':'0.1.0'}]},'guest_lock_graph')
        a,b=step('guest-metadata',['cargo','metadata','--locked','--offline','--format-version','1'],guest,30)
        need(not b,'guest_metadata_stderr')
        record['ordinary_graph']=metadata_gate(a,str(guest))
        gt=owned/'target-guest';exe=gt/'release/igata-guest'
        need(not gt.exists(),'fresh_guest_target')
        a,b=step('guest-build',['cargo','build','--locked','--offline','--release','-j1','--bin','igata-guest','--target-dir',gt,'--message-format=json'],guest,180)
        build_gate(a,str(exe));record['consumer_binary_sha256']=digest_file(exe)
        need(digest_file(main)==sha(consumer) and digest_file(lock)==record['guest_lock_sha256'],'ordinary_input_identity')
        # Single launch of the exact program. It executes six typed calls.
        a,b=step('guest-execute',[exe],guest,30)
        result=outcome(0,a,b);after,after_tree=snapshot(guest)
        need(set(after)==set(original)|{'src/main.rs','Cargo.lock'} and all(after[k]==original[k] for k in original),'generated_source_unchanged')
        filtered=[x for x in after_tree if x[0] not in ('src/main.rs','Cargo.lock')]
        need(filtered==tree and digest_file(main)==sha(consumer) and digest_file(lock)==record['guest_lock_sha256'] and
             digest_file(exe)==record['consumer_binary_sha256'],'artifact_identity_after')
        record.update(result);record['guard']=g.snapshot()
        base_identity(base)
        seal(out,'result.json',record)
        compact('COMPLETE',{'status':record['status'],'actual_calls':6,'instances':3,'errno':record['errno'],
                            'observed_fuel':record['observed_fuel'],'generated_tree_sha256':record['generated_tree_sha256'],
                            'compiler_sha256':record['compiler_sha256'],'consumer_binary_sha256':record['consumer_binary_sha256'],
                            'guest_lock_sha256':record['guest_lock_sha256'],'guard':record['guard'],
                            'receipt_sha256':digest_file(out/'result.json'),'candidate_adopted':False})
        return 0
    except (ValueError,Stop,OSError,RuntimeError,subprocess.SubprocessError,KeyError,TypeError,AssertionError) as exc:
        record['status']='not_verified';record['actual_calls']=None
        for key in ('instances','errno','observed_fuel'):
            record.pop(key,None)
        reason=exc.args[0] if type(exc) in (ValueError,Stop) and len(exc.args)==1 and type(exc.args[0]) is str and re.fullmatch(r'[a-z0-9_]{1,64}',exc.args[0]) else 'unknown_or_unpublishable'
        record['failure_category']=reason
        record['failure_stage']=g.last.get('stage') if g is not None and g.last else 'guard_or_setup'
        record['last_child']=g.last if g is not None else None
        seal(out,'failure.json',record)
        compact('FAILURE',{'status':'not_verified','failure_stage':record['failure_stage'],'failure_category':reason,'last_child':record['last_child'],
                           'receipt_sha256':digest_file(out/'failure.json'),'candidate_adopted':False})
        return 1
def main():
    p=argparse.ArgumentParser()
    p.add_argument('--base',required=True,type=Path);p.add_argument('--owned',required=True,type=Path);p.add_argument('--out',required=True,type=Path)
    ns=p.parse_args();base=ns.base.resolve(strict=True)
    wat,consumer,syn=preflight(base)
    compact('PREFLIGHT',{'base':BASE,'tree':TREE,'synthetic':syn,'manifest_sha256':digest_file(ROOT/'materials-sha256.json')})
    need(os.environ.get('GITHUB_ACTIONS')=='true' and os.environ.get('RUNNER_OS')=='Linux','hosted_only')
    temp=Path(os.environ['RUNNER_TEMP']).resolve(strict=True);owned=ns.owned.resolve();out=ns.out.resolve()
    need(owned.parent==temp and out.parent==temp and owned!=out and not owned.exists() and not out.exists(),'fresh_owned_scope')
    owned.mkdir();out.mkdir();(owned/'raw').mkdir();(owned/'tmp').mkdir()
    return actual(base,owned,out,wat,consumer)
if __name__=='__main__':
    try:
        raise SystemExit(main())
    except (AssertionError,ValueError,OSError,RuntimeError,subprocess.SubprocessError,KeyError,TypeError):
        compact('FAILURE',{'status':'preflight_or_receipt_failure','candidate_adopted':False})
        raise SystemExit(1)
