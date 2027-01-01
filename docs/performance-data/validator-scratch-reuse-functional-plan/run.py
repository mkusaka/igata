"""Inert isolated validator scratch-reuse functional experiment. No production adoption."""
import argparse,hashlib,json,os,re,stat,subprocess,sys
from pathlib import Path
from guard import Guard,Stop,need,sha,G,M
import contract

BASE='d38426748a5aca9b803a33f67c43f4a69715475bc9bcc1f3e3b4de8ee2eeec47'
BASE_TREE='f871963d1f40235447937e9eb86e4fe2af401ab1756ae8018fc18df30ba781b6'
TEST_TREE='4516af107469248c6783b0a35fb137711d0ea959396129367e935b7c9ac99f27'
TEST_SRC='91e719956ad513fa847de501cfaefaa540e069589bb9bd96567381cf395d5143'
PROD_TREE='0ce90a708e66102c549e0c21c52574678ee5b8526dc0967f30985818fd80be45'
LOCK='43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737'
RUST='rustc 1.101.0 (4fe83d837 2026-12-22)'
CARGO='cargo 1.101.0 (6b5fa4792 2026-12-16)'
RUST_HASH='4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25'
MOLD='mold 3.1.0 (8293c8b8f50c0fddb35cfb02ec1af445732841c0; compatible with GNU ld)'
MOLD_URL='https://github.com/rui314/mold/releases/download/v3.1.0/mold-3.1.0-x86_64-linux.tar.gz'
MOLD_ASSET_SHA='9254744b9abdc64614d3a1fdd9b651344f5e41d2519e1a17dc41ff65a37bd76d'
MOLD_SHA='552ce17739dc46c89f092a37b61bd38caa98305d80b3abdd8a0fde6aef58b5cc'
PATCHED=('src/lib.rs','src/lower.rs','src/partition.rs','src/partition/scratch_reuse_tests.rs')
TARGET_SIZE=256*M
TEST_TARGET_SIZE=512*M
def digest_file(p):
    st=p.lstat();need(stat.S_ISREG(st.st_mode),'file_type')
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def blob(b):return sha(b'blob '+str(len(b)).encode()+b'\0'+b)
def output_bytes(x):
    def norm(y):
        if isinstance(y,bytes):return {'bytes':len(y),'sha256':sha(y)}
        if isinstance(y,tuple):return [norm(v) for v in y]
        if isinstance(y,list):return [norm(v) for v in y]
        if isinstance(y,dict):return {str(k):norm(v) for k,v in y.items()}
        return y
    return json.dumps(norm(x),sort_keys=True,separators=(',',':')).encode()
def compact(tag,x):
    raw=json.dumps(x,sort_keys=True,separators=(',',':'));need(len(raw)<4096,'compact_bound')
    print('SCRATCH_'+tag+' '+raw,flush=True)
def same(a,b):return type(a) is type(b) and a==b
def good(row,label):
    need(row['exit']==0 and row['guard'] is None,label)
    return row['stdout']
def git(g,label,src,*args):
    row=g.child(label,['git','-C',src,*args],None,src,20)
    return good(row,'git_failed').decode('utf-8','strict').strip()
def initial(g,name,src):
    need(git(g,name+'-head',src,'rev-parse','HEAD')==BASE and git(g,name+'-tree',src,'rev-parse','HEAD^{tree}')==BASE_TREE,'base_identity')
    need(not git(g,name+'-clean',src,'status','--porcelain=v1','--untracked-files=all') and digest_file(src/'Cargo.lock')==LOCK,'source_dirty')
def candidate_prepare(g,mat,candidate):
    d=json.loads((mat/'source-patches.json').read_text());need(set(d)=={'patches','test'},'patch_manifest')
    patches=d['patches'];need([x['path'] for x in patches]==['src/partition.rs','src/lib.rs','src/lower.rs'],'patch_scope')
    for x in patches:
        p=candidate/x['path'];need(p.resolve()==p.absolute(),'source_symlink')
        old=p.read_bytes();need(blob(old)==x['old'],'patch_old')
        lines=old.decode('utf-8','strict').splitlines(keepends=True)
        previous=len(lines)+1
        for a,b,new in sorted(x['changes'],reverse=True):
            need(1<=a<=b<previous and lines[b-1].endswith('\n'),'patch_span')
            lines[a-1:b]=[new+'\n'];previous=a
        new=''.join(lines).encode();need(len(new)==x['bytes'] and sha(new)==x['sha'] and blob(new)==x['post'],'patch_post')
        p.write_bytes(new)
    test=d['test'];need(test=={'bytes':12812,'sha256':'ee575d15a018d62fb89cd62693a7b5c40d55ada2e0089c8d77521d19c3a8a640','blob':'0215f1e0832b4b2599db0193bd224a50f7132f12cdbab8e39f6215a4dd4fe109'},'test_pin')
    testb=(mat/'scratch_reuse_tests.rs.in').read_bytes();need(len(testb)==test['bytes'] and sha(testb)==test['sha256'] and blob(testb)==test['blob'],'test_source')
    # Independently confirm the production-only candidate before attaching tests.
    git(g,'candidate-add-production',candidate,'add','--','src/partition.rs','src/lib.rs','src/lower.rs')
    need(git(g,'candidate-production-tree',candidate,'write-tree')==PROD_TREE,'production_candidate_tree')
    partition=candidate/'src/partition.rs';part=partition.read_bytes()+b'\n#[cfg(test)]\nmod scratch_reuse_tests;\n'
    need(len(part)==5321 and sha(part)=='698716a6b4ec5fb060c74ad366130823f13f77b156e6b8adeb3b0e5a6411fae8' and blob(part)=='a19107457170b7cfe0389ea2baf68c7eead07212b0aa0004be4834bd085b094e','test_partition')
    partition.write_bytes(part)
    td=candidate/'src/partition';td.mkdir(exist_ok=False)
    with (td/'scratch_reuse_tests.rs').open('xb') as fh:fh.write(testb)
    git(g,'candidate-add-test',candidate,'add','--','src/partition.rs','src/partition/scratch_reuse_tests.rs')
    need(git(g,'candidate-test-tree',candidate,'write-tree')==TEST_TREE,'test_candidate_tree')
    need(not git(g,'candidate-unstaged',candidate,'diff','--name-only') and tuple(git(g,'candidate-staged',candidate,'diff','--cached','--name-only').splitlines())==PATCHED,'test_candidate_scope')
    need(git(g,'candidate-test-src-tree',candidate,'rev-parse',TEST_TREE+':src')==TEST_SRC,'test_candidate_src_tree')
    g.check(False)
    return {'production_tree':PROD_TREE,'test_bearing_tree':TEST_TREE,'test_src_tree':TEST_SRC,'test_sha256':test['sha256']}
def setup(g,owned,a):
    tmp=owned/'tmp';tmp.mkdir()
    env={k:os.environ[k] for k in ('PATH','HOME','LANG','SSL_CERT_FILE','SSL_CERT_DIR') if k in os.environ}
    env.update(CARGO_HOME=str(owned/'cargo-home'),RUSTUP_HOME=str(owned/'rustup'),RUSTUP_TOOLCHAIN='1.101.0',
        CARGO_INCREMENTAL='0',CARGO_PROFILE_DEV_DEBUG='0',RUSTFLAGS='-C link-arg=-fuse-ld=mold',CARGO_BUILD_JOBS='1',
        TMPDIR=str(tmp),TMP=str(tmp),TEMP=str(tmp),PYTHONDONTWRITEBYTECODE='1',RUST_BACKTRACE='0')
    def cmd(label,argv,limit=30):return good(g.child(label,argv,env,a,limit),'setup_child')
    cmd('install-rust',['rustup','toolchain','install','1.101.0','--profile','minimal','--no-self-update'],240)
    need(cmd('rust-version',['rustc','--version']).decode().strip()==RUST and cmd('cargo-version',['cargo','--version']).decode().strip()==CARGO,'rust_toolchain')
    verbose=cmd('rust-verbose',['rustc','-Vv']).decode()
    need('commit-hash: '+RUST_HASH+'\n' in verbose and 'host: x86_64-unknown-linux-gnu\n' in verbose,'rust_identity')
    archive=owned/'mold.tar.gz';moldroot=owned/'mold';moldroot.mkdir()
    cmd('fetch-mold',['curl','--silent','--show-error','--fail','--location','--proto','=https','--tlsv1.2','--output',archive,MOLD_URL],180)
    need(digest_file(archive)==MOLD_ASSET_SHA,'mold_asset')
    cmd('extract-mold',['tar','-xzf',archive,'-C',moldroot],45)
    mold=moldroot/'mold-3.1.0-x86_64-linux/bin/mold';need(digest_file(mold)==MOLD_SHA,'mold_sha')
    need(cmd('mold-version',[mold,'--version']).decode().strip()==MOLD,'mold_version')
    env['PATH']=str(mold.parent)+os.pathsep+env['PATH']
    cmd('cargo-fetch',['cargo','fetch','--locked','--target','x86_64-unknown-linux-gnu'],180)
    env['CARGO_NET_OFFLINE']='true'
    return env
def release(g,src,target,env,arm):
    need(not target.exists(),'target_not_fresh')
    row=g.child('build-'+arm,['cargo','build','--locked','--offline','--release','--bin','igata','-j1','--target-dir',target],env,src,480)
    good(row,'compiler_build')
    need(bool(re.search(rb'(?m)^\s*Compiling igata v[^\s]+ ',row['stderr'])),'root_not_fresh')
    binary=target/'release/igata';need(os.access(binary,os.X_OK),'compiler_executable')
    identity=digest_file(binary);g.check(False)
    need(digest_file(src/'Cargo.lock')==LOCK,'lock_changed')
    return binary,identity
def test_command(group,target):
    pre=['cargo','test','--locked','--offline','-j1','--target-dir',target]
    if group=='unit':return pre+['--lib','partition::scratch_reuse_tests::','--','--test-threads=1']
    if group=='compiler_parallel':return pre+['--test','compiler','parallel_codegen_is_byte_identical','--','--exact','--test-threads=1']
    if group=='compiler_invalid':return pre+['--test','compiler','rejects_bad_inputs_including_unused_code','--','--exact','--test-threads=1']
    if group=='output':return pre+['--test','output','--','--test-threads=1']
    if group=='relaxed':return pre+['--test','proposals','relaxed_validation_is_explicit_and_checks_dead_immediates','--','--exact','--test-threads=1']
    if group=='leaf':return pre+['--test','leaf','--','--test-threads=1']
    raise Stop('test_group')
def tests(g,candidate,target,env):
    need(not target.exists(),'test_target_not_fresh')
    rows=[]
    for group,expected in contract.TESTS.items():
        row=g.child('test-'+group,test_command(group,target),env,candidate,240)
        good(row,'selected_test_failed')
        contract.check_test_stdout(row['stdout'],expected)
        rows.append({**row,'group':group})
        compact('TEST_GROUP',{'group':group,'names':list(expected),'exit':row['exit'],'stdout_sha256':sha(row['stdout']),'stderr_sha256':sha(row['stderr'])})
    return contract.check_tests(rows)
def generations(g,owned,env,binaries,identities):
    inputs=owned/'inputs';inputs.mkdir();dest=owned/'outputs';dest.mkdir()
    paths={}
    for key,data in contract.fixtures().items():
        p=inputs/(key+'.wat')
        with p.open('xb') as f:f.write(data)
        need(digest_file(p)==contract.FIXTURE_PINS[key][1],'fixture_write_identity');paths[key]=p
    rows=[];published=[]
    def check_bins():
        for arm,p in binaries.items():need(digest_file(p)==identities[arm],'binary_changed')
    for i,cell in enumerate(contract.matrix()):
        g.check(False);check_bins()
        key=cell.destination();out=dest/('-'.join(str(v) for v in key))
        before=None if cell.phase=='first' else contract.snapshot(out)
        if cell.phase=='first':need(not out.exists(),'first_destination_exists')
        expected=1 if cell.phase=='reject' else 0
        row=g.child('compile-%03d'%i,cell.argv(binaries[cell.arm],paths[cell.fixture],out),env,owned,120)
        contract.child_ok(row,expected)
        if cell.phase=='first':
            with (out/'scratch-reuse-unrelated.txt').open('xb') as fh:fh.write(contract.UNRELATED)
        after=contract.snapshot(out);g.check(False)
        contract.shape(after,'regular' if expected else cell.fixture,cell.scope)
        need(before is None or before==after,'changed_existing_tree')
        rows.append({**row,'cell':cell,'before':before,'after':after})
        pub={'cell':list(cell),'exit':row['exit'],'compiler_sha256':identities[cell.arm],
             'fixture_sha256':contract.FIXTURE_PINS[cell.fixture][1],
             'stdout_bytes':len(row['stdout']),'stdout_sha256':sha(row['stdout']),'stderr_bytes':len(row['stderr']),'stderr_sha256':sha(row['stderr']),
             'tree_sha256':sha(output_bytes(contract.content_state(after))),'tree_with_mtime_sha256':sha(output_bytes(after)),
             'before_with_mtime_sha256':None if before is None else sha(output_bytes(before))}
        compact('CELL',pub);published.append(pub)
    result=contract.check_cli(rows)
    check_bins()
    return result,published
def main():
    ap=argparse.ArgumentParser()
    for k in ('baseline','candidate','materials','owned','evidence'):ap.add_argument('--'+k,type=Path,required=True)
    a=ap.parse_args();base,cand,mat,owned,out=(getattr(a,k).resolve() for k in ('baseline','candidate','materials','owned','evidence'))
    need(not any(x==y or x in y.parents or y in x.parents for i,x in enumerate((base,cand,mat,owned,out)) for y in (base,cand,mat,owned,out)[i+1:]),'root_overlap')
    need(os.environ.get('GITHUB_ACTIONS')=='true' and os.environ.get('RUNNER_OS')=='Linux','hosted_only')
    temp=Path(os.environ['RUNNER_TEMP']).resolve(strict=True);need(owned.parent==temp and out.parent==temp and not owned.exists() and not out.exists(),'scratch_identity')
    owned.mkdir();out.mkdir();at=owned/'target-A';bt=owned/'target-B';tt=owned/'target-tests'
    receipt={'schema':1,'status':'not_verified','base':BASE,'base_tree':BASE_TREE,'candidate_adopted':False,'scope':'isolated validator allocation scratch-reuse functional only; no performance or whole-native proof'}
    g=None
    try:
        g=Guard(owned,base,cand,mat,out,{'A':(at,TARGET_SIZE),'B':(bt,TARGET_SIZE),'tests':(tt,TEST_TARGET_SIZE)})
        initial(g,'baseline',base);initial(g,'candidate',cand)
        receipt['candidate_source']=candidate_prepare(g,mat,cand)
        env=setup(g,owned,base)
        ba,ah=release(g,base,at,env,'A');bb,bh=release(g,cand,bt,env,'B')
        need(ah!=bh,'compiler_binary_identity')
        binaries={'A':ba,'B':bb};ids={'A':ah,'B':bh};receipt['compiler_sha256']=ids
        # Exact selected candidate-only test harness before full functional parity.
        receipt['tests']=tests(g,cand,tt,env)
        receipt['cli'],receipt['cells']=generations(g,owned,env,binaries,ids)
        need(git(g,'baseline-final-clean',base,'status','--porcelain=v1','--untracked-files=all')=='' and git(g,'baseline-final-head',base,'rev-parse','HEAD^{tree}')==BASE_TREE,'baseline_after')
        need(not git(g,'candidate-final-unstaged',cand,'diff','--name-only') and git(g,'candidate-final-tree',cand,'write-tree')==TEST_TREE and tuple(git(g,'candidate-final-staged',cand,'diff','--cached','--name-only').splitlines())==PATCHED,'candidate_after')
        need(not git(g,'candidate-final-untracked',cand,'ls-files','--others','--exclude-standard'),'candidate_untracked')
        need(digest_file(base/'Cargo.lock')==LOCK and digest_file(cand/'Cargo.lock')==LOCK,'lock_after')
        receipt['guard']=g.final();receipt['status']='verified_isolated_scratch_reuse_functional'
    except Exception as e:
        receipt['failure']={'reason':str(e) if type(e) is Stop and len(e.args)==1 and re.fullmatch(r'[a-z0-9_]+',str(e)) else 'unaccepted_or_unknown','stage':g.stage if g else 'guard_setup'}
    if g:receipt['stage_records']=g.records
    raw=json.dumps(receipt,sort_keys=True,indent=2).encode()+b'\n';need(len(raw)<=25*M,'artifact_limit')
    (out/'receipt.json').write_bytes(raw)
    compact('FINAL',{'status':receipt['status'],'receipt_sha256':sha(raw),**{k:receipt[k] for k in ('tests','cli','failure','compiler_sha256','guard') if k in receipt}})
    return 0 if receipt['status']=='verified_isolated_scratch_reuse_functional' else 1
if __name__=='__main__':
    try:raise SystemExit(main())
    except (Stop,OSError,ValueError,RuntimeError):raise SystemExit('scratch reuse experiment refused')
