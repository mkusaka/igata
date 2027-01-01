"""Fresh mixed-CFG proof-only experiment. No normal guest sources are replaced."""
from __future__ import annotations
import argparse, hashlib, json, os, re, shutil, signal, stat, subprocess, sys, time
from pathlib import Path

BASE="92f87565da4154d702a93f49c5d89b627aec5c33e6ad9b94478c7bf844780a31"
TREE="711091708761e439e38751df75f29d56c89b68e69c53396ae03f7c4361f198f8"
LOCK="43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737"
HEX="7d9d4328065548db683c225f56ff479c01d0491c3c79d241ce058b0ef2dd6234"
WASM="76e7d41e0e5dcdf3b93b679c6608ae7f6dae7b1e87e4d878fe55ab048a68d189"
RUST="4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25"
VER="0.2026.12.27.fb52791"; BUNDLE="5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75"
TOOL={"verus":"e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8","rust_verify":"94945514e48928efc2c1e3589d65debd7be7f51a7d8ef238ffa4988f4d534a21","z3":"e583c4186a45e72411fa2cb2048401eed03f0f8e5f24694676a8f6271a50b765","vstd.vir":"b9d17932cd505ad723e48c6afc95bd29845fa182aac294cd8c1bbadc092d73a0","libvstd.rlib":"3f868322834bdfcb9989b329582d594a5fe608da26848717d1103e4ff571c461","version.json":"e6714fd6284a22ba57280591473f072058c2a5ea2292566078622ed74caac5ea"}
MATERIAL={"mixed_control_sidecar.py":"a1efdaff01e91a67d7eff9fbe0e1fa6cbe94e33169ca3c4141684e3435b411ca","pick_client.rs.in":"93b9040d9e1c5ece03072268582f4064a4f0d716da906c22a6ea5e58896807ca","repeat_client.rs.in":"7a8149968092e1bbd78ab2a584e4bf918f4112975148460904480d5c4fc4b679"}
G=1<<30;M=1<<20
class Refused(RuntimeError): pass
def need(x,tag):
    if not x:raise Refused(tag)
def digest(bs):return hashlib.sha256(bs).hexdigest()
def sha(p):
    need(p.is_file() and not p.is_symlink(),"non_regular_file")
    h=hashlib.sha256()
    with p.open("rb") as f:
        for b in iter(lambda:f.read(M),b""):h.update(b)
    return h.hexdigest()
def jread(p):
    need(p.stat().st_size<=8*M,"json_size")
    def obj(pairs):
        d=dict(pairs);need(len(d)==len(pairs),"duplicate_json_key");return d
    return json.loads(p.read_text("utf8"),object_pairs_hook=obj)
def hs(v):return type(v) is str and re.fullmatch("[0-9a-f]{64}",v) is not None
def exact(a,b):return type(a) is type(b) and a==b
def pure_guard(used,free,ram,cgroup_ok,elapsed):
    need(used<=5*G,"scratch_limit");need(free>=10*G,"disk_floor")
    need(ram>=4*G,"ram_floor");need(cgroup_ok,"cgroup_event");need(elapsed<=43*60,"job_timeout")
def physical(root):
    # Count directories, symlinks and files by unique inode, including hardlinks.
    seen=set();n=0
    for here,dirs,files in os.walk(root,followlinks=False):
        for p in [Path(here),*(Path(here)/x for x in dirs),*(Path(here)/x for x in files)]:
            try:s=p.lstat()
            except FileNotFoundError:continue
            k=(s.st_dev,s.st_ino)
            if k not in seen:seen.add(k);n+=s.st_blocks*512
    return n
def cgroup_headroom():
    v2=[line.split(':',2)[2] for line in Path('/proc/self/cgroup').read_text().splitlines() if line.startswith('0::')]
    if len(v2)!=1 or not v2[0].startswith('/'):raise RuntimeError('cgroup-v2-required')
    root=Path('/sys/fs/cgroup').resolve(strict=True)
    group=(root/v2[0].lstrip('/')).resolve(strict=True)
    if not group.is_relative_to(root):raise RuntimeError('cgroup-identity')
    limits=[]
    for ancestor in (group,*group.parents):
        if not ancestor.is_relative_to(root):break
        limit_path=ancestor/'memory.max';used_path=ancestor/'memory.current'
        if ancestor==root and not limit_path.exists() and not used_path.exists():continue
        limit=limit_path.read_text().strip()
        used=int(used_path.read_text())
        if limit!='max':limits.append(max(0,int(limit)-used))
    return min(limits) if limits else None

OOM_KEYS=('cgroup_oom','cgroup_oom_kill','system_oom_kill','oom_cgroup_dev','oom_cgroup_inode')
def selected_counters(path, keys):
    found={}
    for line in path.read_text().splitlines():
        columns=line.split()
        if columns and columns[0] in keys:
            if len(columns)!=2 or columns[0] in found or not columns[1].isdigit():
                raise ValueError('invalid or duplicate OOM counter')
            found[columns[0]]=int(columns[1])
    if set(found)!=set(keys):
        raise ValueError('required OOM counter unavailable')
    return found
def oom_observation(proc_cgroup=Path('/proc/self/cgroup'), cgroup_root=Path('/sys/fs/cgroup'), vmstat=Path('/proc/vmstat')):
    # The actual compiler/child process groups inherit this runner's v2 memory cgroup.
    # Also require the system-wide Linux OOM-kill count. No path or raw event data is logged.
    try:
        v2=[line.split(':',2)[2] for line in proc_cgroup.read_text().splitlines() if line.startswith('0::')]
        if len(v2)!=1 or not v2[0].startswith('/'):
            raise ValueError('unique v2 memory cgroup unavailable')
        root=cgroup_root.resolve(strict=True);group=(root/v2[0].lstrip('/')).resolve(strict=True)
        if not group.is_relative_to(root):
            raise ValueError('cgroup path outside mounted v2 hierarchy')
        identity=group.stat()
        local=selected_counters(group/'memory.events',('oom','oom_kill'))
        system=selected_counters(vmstat,('oom_kill',))
        # Detect a cgroup move or replacement during the observation itself.
        later=group.stat()
        if (identity.st_dev,identity.st_ino)!=(later.st_dev,later.st_ino) or v2!=[line.split(':',2)[2] for line in proc_cgroup.read_text().splitlines() if line.startswith('0::')]:
            raise ValueError('memory cgroup identity changed during observation')
        return {'cgroup_oom':local['oom'],'cgroup_oom_kill':local['oom_kill'],'system_oom_kill':system['oom_kill'],'oom_cgroup_dev':identity.st_dev,'oom_cgroup_inode':identity.st_ino}
    except (OSError,ValueError,RuntimeError):
        return {key:None for key in OOM_KEYS}
def oom_unchanged(initial,obs):
    return all(type(initial.get(k)) is int and initial[k]>=0 and type(obs.get(k)) is int and obs[k]==initial[k] for k in OOM_KEYS)


def cgroup():
    obs=oom_observation()
    need(all(type(obs.get(k)) is int and obs[k]>=0 for k in OOM_KEYS),"oom_observation")
    return tuple(obs[k] for k in OOM_KEYS),cgroup_headroom()
class Guard:
    def __init__(self,s,src,mat,out):
        self.s=s;self.volumes=(s,src,mat,out);self.start=time.monotonic()
        self.events,_=cgroup();self.events_last=self.events;self.fs_initial={v.stat().st_dev:shutil.disk_usage(v).used for v in self.volumes};self.peak=0;self.peak_growth=0;self.disk=None;self.ram=None;self.records={};self.stage="preflight"
    def check(self):
        size=physical(self.s);disks={v.stat().st_dev:shutil.disk_usage(v) for v in self.volumes}
        need(set(disks)==set(self.fs_initial),"volume_identity")
        growth=sum(max(0,d.used-self.fs_initial[k]) for k,d in disks.items());self.peak_growth=max(self.peak_growth,growth)
        free=min(d.free for d in disks.values())
        ram=1024*int(next(x.split()[1] for x in Path("/proc/meminfo").read_text().splitlines() if x.startswith("MemAvailable:")))
        ev,allow=cgroup();self.events_last=ev
        if allow is not None:ram=min(allow,ram)
        self.peak=max(self.peak,size);self.disk=free if self.disk is None else min(self.disk,free)
        self.ram=ram if self.ram is None else min(self.ram,ram)
        pure_guard(max(size,growth),free,ram,self.events==ev,time.monotonic()-self.start)
    def run(self,label,argv,env,cwd,limit):
        self.stage=label;self.check();need(label not in self.records,"duplicate_stage")
        pth=self.s/(label+".raw");start=time.monotonic();code=None
        with pth.open("xb") as raw:
            p=subprocess.Popen([str(x) for x in argv],cwd=cwd,env=env,stdin=subprocess.DEVNULL,stdout=raw,stderr=subprocess.STDOUT,start_new_session=True)
            try:
                while p.poll() is None:
                    self.check();need(time.monotonic()-start<=limit,"stage_timeout")
                    need(pth.stat().st_size<=4*M,"stage_log_limit");time.sleep(.30)
                code=p.wait();self.check();need(pth.stat().st_size<=4*M,"stage_log_limit")
            finally:
                if p.poll() is None:
                    try:os.killpg(p.pid,signal.SIGKILL)
                    except ProcessLookupError:pass
                    try:p.wait(timeout=10)
                    except subprocess.TimeoutExpired:raise Refused("child_cleanup") from None
                self.records[label]={"exit":code,"bytes":pth.stat().st_size,"raw_sha256":sha(pth)}
                print(json.dumps({"stage":label,**self.records[label]},sort_keys=True),flush=True)
        need(code==0,"child_exit");return pth
def git(src,*args):
    return subprocess.check_output(["git",*args],cwd=src,stderr=subprocess.DEVNULL,timeout=15,text=True).strip()
def source_id(src):
    need(git(src,"rev-parse","HEAD")==BASE and git(src,"rev-parse","HEAD^{tree}")==TREE
         and not git(src,"status","--porcelain","--untracked-files=all") and sha(src/"Cargo.lock")==LOCK,"source_drift")
def tool_hashes(verus):
    need({name:sha(verus.parent/name) for name in TOOL}==TOOL,"tool_drift")
def counts(o):
    need(type(o) is dict and o=={"Pick":55,"RepeatUntilZero":273}
         and all(type(n) is int for n in o.values()),"ordinary_cases")
def inventory(path):
    j=jread(path);need(set(j)=={"schema","sha256","files"} and exact(j["schema"],1) and hs(j["sha256"]) and bool(j["files"]),"whole_guest_shape")
    return j

def modes(p):
    # Include empty directories and permission bits; the sidecar inventory checks all file bytes.
    entries=[]
    for x in sorted(p.rglob("*")):
        m=x.lstat().st_mode
        need(stat.S_ISDIR(m) or stat.S_ISREG(m),"non_regular_guest")
        entries.append([x.relative_to(p).as_posix(),"dir" if stat.S_ISDIR(m) else "file",stat.S_IMODE(m)])
    need(bool(entries),"empty_guest")
    return digest(json.dumps(entries,ensure_ascii=True,separators=(",",":")).encode())

def final_checks(a,b,tree,compiler,verus_hash,sidecar_receipt,ordinary_receipt):
    need(a["status"]=="verified_two_fresh_source_free_control_exports" and exact(a["schema"],1),"sidecar_status")
    need(a["compiler"]=={"source_commit":BASE,"source_tree":TREE,"compiler_sha256":compiler,"verus_sha256":verus_hash},"sidecar_compiler")
    need(a["ordinary_before_sha256"]==a["ordinary_after_proofs_sha256"]==tree,"sidecar_tree")
    need(set(a["controls"])==set(a["identity"])=={"Pick","RepeatUntilZero"} and len(a["stages"])==10,"sidecar_cases")
    groups={}
    for export,n in (("Pick",5),("RepeatUntilZero",7)):
        ids=a["identity"][export]
        need(set(ids)=={"pin","target","body_sha256","proof_source_sha256","artifacts","lineage","selected_input_body_sha256"} and
             all(hs(ids[k]) for k in ("pin","body_sha256","proof_source_sha256","selected_input_body_sha256")),"export_identity")
        need(exact(ids['target'],0 if export=='Pick' else 1) and type(ids['lineage']) is dict and set(ids['lineage'])==({'origin'} if export=='Pick' else {'origin','failure','frame'}) and all(hs(v) for v in ids['lineage'].values()),"export_origin")
        crate="igata_cfg_pick" if export=="Pick" else "igata_cfg_repeat"
        art={crate+".vir","lib"+crate+".rlib","typed_control_spec.vir","libtyped_control_spec.rlib"}
        need(type(ids["artifacts"]) is dict and set(ids["artifacts"])==art and all(hs(h) for h in ids["artifacts"].values()),"proof_artifacts")
        checks=a["controls"][export]
        fixed={"opposite_pin","opposite_self_consistent","wrong_input","wrong_ordinary_bytes","source_in_bundle",
               "self_consistent_wrong_target","self_consistent_wrong_row","self_consistent_wrong_body","self_consistent_wrong_proof_source"}
        changed={k[len("corrupt_"):] for k in checks if k.startswith("corrupt_")}
        expected_reasons={"opposite_pin":"external_pin","opposite_self_consistent":"requested_export","wrong_input":"file_digest","wrong_ordinary_bytes":"whole_guest","source_in_bundle":"bundle_inventory",
            "self_consistent_wrong_target":"artifact_tuple","self_consistent_wrong_row":"artifact_tuple","self_consistent_wrong_body":"artifact_tuple","self_consistent_wrong_proof_source":"artifact_tuple",**{"corrupt_"+k:"file_digest" for k in art}}
        need(set(checks)==fixed|{"corrupt_"+k for k in changed} and changed==art and checks==expected_reasons,"control_coverage")
        rows={k.split("/",1)[1]:r for k,r in a["stages"].items() if k.startswith(export+"/")}
        need(set(rows)=={"producer","positive","wrong_value","wrong_fuel","wrong_partial_frame"},"export_stages")
        totals=[]
        for k,r in rows.items():
            need(set(r)=={"exit","verified","errors","raw_sha256","bytes","wrong_claim_line","timing_observations","source_sha256"}
                 and all(type(r[x]) is int for x in ("exit","verified","errors","bytes","timing_observations")) and 0<r["bytes"]<=131072 and 0<=r['timing_observations']<=16 and
                 all(hs(r[q]) for q in ("source_sha256","raw_sha256")),"strict_row")
            if k in {"producer","positive"}:
                need((r["exit"],r["verified"],r["errors"])==(0,n if k=="producer" else 2,0) and r["wrong_claim_line"] is None,"wrong_positive")
            else:need((r["exit"],r["verified"],r["errors"])==(1,1,1) and exact(r['wrong_claim_line'],{'wrong_value':11,'wrong_fuel':12,'wrong_partial_frame':19}[k]),"unlocated_negative")
            totals.append((r["exit"],r["verified"],r["errors"]))
        need(sorted(totals)==sorted([(0,n,0),(0,2,0),*((1,1,1) for _ in range(3))]),"strict_counts")
        groups[export]={"producer":n,"consumer":2,"expected_failures":3,"identity_refusals":13,"dispatcher_sha256":ids["body_sha256"]}
    need(a["identity"]["Pick"]["pin"]!=a["identity"]["RepeatUntilZero"]["pin"],"same_sidecar_pin")
    need(all(a["identity"]["Pick"]["artifacts"][n]==a["identity"]["RepeatUntilZero"]["artifacts"][n] for n in ("typed_control_spec.vir","libtyped_control_spec.rlib")),"source_model_pin")
    need(b["status"]=="verified_fresh_ordinary_with_two_control_sidecars","ordinary_status")
    counts(b["cases"]);need(sum(b["cases"].values())==328 and b["ordinary_graph"]==["typed-control-consumer","igata-guest"],"ordinary_graph")
    need(b["normal_build_includes_proof_artifacts"] is False and b["whole_native_binary_on_off_comparison"]=="not_performed","isolation_scope")
    need(b["whole_tree_sha256"]==tree and b["proof_receipt_sha256"]==sidecar_receipt and b["ordinary_receipt_sha256"]==ordinary_receipt and type(b['whole_files']) is int and b['whole_files']>0,"ordinary_identity")
    return groups
def perform(src,mat,s,out,g,report):
    vf=src/"verification";driver=mat/"mixed_control_sidecar.py"
    source_id(src)
    need({n:sha(mat/n) for n in MATERIAL}==MATERIAL,"material_pin")
    hexp=vf/"typed_control_demo.wasm.hex";need(sha(hexp)==HEX,"hex_pin")
    wasm=bytes.fromhex(hexp.read_text());need(len(wasm)==109 and digest(wasm)==WASM,"binary_pin")
    host="x86_64-unknown-linux-gnu"
    # Both isolated toolchains/cargo caches, ordinary targets and proof work products are in scratch.
    env={k:os.environ[k] for k in ("PATH","HOME","LANG","SSL_CERT_FILE","SSL_CERT_DIR") if k in os.environ}
    tmp=s/"tmp";tmp.mkdir()
    env.update(RUSTUP_HOME=str(s/"rustup"),CARGO_HOME=str(s/"cargo"),TMPDIR=str(tmp),TMP=str(tmp),TEMP=str(tmp),
        PYTHONDONTWRITEBYTECODE="1",CARGO_INCREMENTAL="0",CARGO_BUILD_JOBS="1",CARGO_PROFILE_DEV_DEBUG="0",
        RUSTFLAGS="-C debuginfo=0",RUSTUP_TOOLCHAIN="1.101.0",RUSTUP_NO_UPDATE_CHECK="1",RUST_BACKTRACE="0")
    pe={**env,"RUSTUP_TOOLCHAIN":"1.100.1-"+host}
    def go(k,argv,lim,e=env,cwd=src):return g.run(k,argv,e,cwd,lim)
    def pys(k,script,args,lim,e):return go(k,[sys.executable,"-B",script,*args],lim,e)
    pys("self-test",driver,["self-test","--input-hex",hexp],45,env)
    for label,version in [("ordinary","1.101.0-"+host),("proof","1.100.1-"+host)]:
        go("install-"+label,["rustup","toolchain","install",version,"--profile","minimal","--no-self-update"],240)
    rust=go("rustc-version",["rustc","-Vv"],15).read_text();cargo=go("cargo-version",["cargo","-V"],15).read_text().strip()
    need("release: 1.101.0\n" in rust and "commit-hash: "+RUST+"\n" in rust and cargo=="cargo 1.101.0 (6b5fa4792 2026-12-16)","ordinary_toolchain")
    zipfile=s/"verus.zip";url="https://github.com/verus-lang/verus/releases/download/release/"+VER+"/verus-"+VER+"-x86-linux.zip"
    go("fetch-verus",["curl","--silent","--show-error","--fail","--location","--proto","=https","--tlsv1.2","--output",zipfile,url],200)
    need(sha(zipfile)==BUNDLE,"archive_pin")
    tool=s/"tool";tool.mkdir();go("expand-verus",["unzip","-q",zipfile,"-d",tool],120)
    ver=tool/"verus-x86-linux/verus";tool_hashes(ver)
    blog=go("verus-version",[ver,"--version"],30,pe)
    need(sha(blog)=="924a8098221ad21a36b156cef59f54bb2581dec4996a3c9564cc7daead89a4e0","verus_banner_bytes")
    banner=blog.read_text().strip()
    expected=jread(vf/"typed_control_initial_evidence.json")["actual"]["verifier_version"]
    need(banner==expected,"verus_banner")
    report["pinned_rust_commit"]=RUST;report["verus"]=TOOL
    go("fetch-locked",["cargo","fetch","--locked","--target",host],200)
    target=s/"compiler-target";need(not target.exists(),"compiler_not_fresh")
    build=go("fresh-compiler",["cargo","build","--offline","--locked","--bin","igata","--target-dir",target],480)
    exe=target/"debug/igata";csha=sha(exe)
    need(bool(re.search(rb"(?m)^\s*Compiling igata v[^\s]+ ",build.read_bytes())) and os.access(exe,os.X_OK),"build_identity")
    report["compiler_sha256"]=csha
    def recheck():
        need(sha(exe)==csha and sha(src/"Cargo.lock")==LOCK,"compiler_drift")
        tool_hashes(ver)
    # A second genuine clean generation, not a constructed baseline or a template substitution.
    ref=s/"reference";ref.mkdir();(ref/"input.wasm").write_bytes(wasm)
    go("reference-generate",[exe,"compile",ref/"input.wasm","-o",ref/"guest"],90)
    ref_inv=ref/"inventory.json"
    pys("reference-inventory",driver,["inventory","--guest",ref/"guest","--out",ref_inv],30,env)
    base=inventory(ref_inv);orig_modes=modes(ref/"guest");report["reference_tree_sha256"]=base["sha256"];report["reference_file_modes_sha256"]=orig_modes
    origin=s/"origin";failure=s/"failure";frame=s/"frame"
    limit=["--min-free-bytes",str(10*G),"--timeout","120"]
    pys("actual-control",vf/"verify_typed_control_demo.py",["--igata-bin",exe,"--verus",ver,"--output",origin,*limit],600,pe)
    def whole(k):
        p=s/(k+".json");pys(k,driver,["inventory","--guest",origin/"guest","--out",p],30,env)
        need(inventory(p)==base and modes(origin/"guest")==orig_modes,"whole_guest_drift")
    whole("origin-inventory");recheck()
    e=jread(origin/"evidence.json");u=jread(origin/"unsupported-control.json");prep=jread(origin/"preparation-control.json")
    need(e["status"]=="verified_named_typed_control_artifact" and e["compiler_sha256"]==csha and e["input_sha256"]==WASM and sha(origin/"input.wasm")==WASM,"origin_identity")
    need(prep["status"]=="prepared_not_verified" and u["status"]=="unsupported_input" and u["compiler_invoked"] is False and u["solver_invoked"] is False,"wrong_depth")
    pyver=["--artifact",origin,"--export-name","RepeatUntilZero","--verus",ver,*limit]
    pys("failure-progress",vf/"verify_countdown_failure.py",[*pyver,"--output",failure],450,pe)
    pys("failure-frame",vf/"verify_countdown_failure_frame.py",[*pyver,"--failure-proof",failure,"--output",frame],450,pe)
    # Pinned original strict predecessor checks; do not count a stale receipt as a fresh pass.
    import importlib.util
    spec=importlib.util.spec_from_file_location("suite_checks",vf/"verus/run_suite.py")
    suite=importlib.util.module_from_spec(spec);spec.loader.exec_module(suite)
    need(suite.check_countdown_failure_frame_receipt(jread(frame/"evidence.json"),e,jread(failure/"evidence.json")),"predecessor_receipt")
    whole("before-sidecar");recheck()
    side=s/"sidecar";sres=side/"control-sidecar-result.json"
    pys("prove-sidecars",driver,["prove","--repo",src,"--igata-bin",exe,"--origin",origin,"--failure",failure,"--frame",frame,
         "--baseline-inventory",ref_inv,"--verus",ver,"--out",side,"--compiler-ref",BASE,"--compiler-tree",TREE,
         "--compiler-sha256",csha,"--verus-sha256",TOOL["verus"],"--timeout","120"],720,pe)
    recheck();whole("after-sidecar")
    ot=s/"ordinary-target"
    pys("ordinary",vf/"check_ordinary_typed_control.py",[origin,"--target-dir",ot],180,env)
    end=s/"final-ordinary.json"
    pys("check-ordinary",driver,["check-ordinary","--origin",origin,"--result",sres,"--baseline-inventory",ref_inv,"--out",end],45,env)
    whole("after-ordinary");recheck()
    sideout=jread(sres);ordinary=jread(end);oreceipt=origin/"ordinary-evidence.json"
    report["exports"]=final_checks(sideout,ordinary,base["sha256"],csha,TOOL["verus"],sha(sres),sha(oreceipt))
    report["stages_verified"]={k:{x:r[x] for x in ("exit","verified","errors","raw_sha256","bytes","wrong_claim_line","source_sha256")} for k,r in sideout["stages"].items()}
    # Refusal reasons can contain private paths; retain only their exact digests.
    report["control_refusal_sha256"]={x:{k:digest(v.encode()) for k,v in controls.items()} for x,controls in sideout["controls"].items()}
    report["source_and_overlay_sha256"]={x:{k:i[k] for k in ("pin","body_sha256","proof_source_sha256","selected_input_body_sha256")} for x,i in sideout["identity"].items()}
    oread=jread(oreceipt);counts(oread["cases"]);need(exact(oread["total_cases"],328) and oread["fresh_explicit_scratch_target"] is True,"ordinary_original")
    report["ordinary"]={"cases":{"Pick":55,"RepeatUntilZero":273},"total":328,"packages":["typed-control-consumer","igata-guest"],"proof_on_off_binary_compared":False}
    report["proof_receipt_sha256"]=sha(sres);report["ordinary_receipt_sha256"]=sha(oreceipt);report["final_ordinary_sha256"]=sha(end)
    report["generated_file_count"]=len(base["files"])
    source_id(src);g.check()

def failure_diagnostic(guard, scratch, err, good):
    if guard is None or good or guard.stage!='prove-sidecars' or type(err) is not Refused or str(err)!='child_exit':
        return None
    # The workflow invokes Python with -I: do not depend on ambient sys.path.
    withheld={"schema":1,"status":"not_verified","diagnostic":"substage_unavailable",
              "last_checkpoint":None,"export":None,"case":None,"reason_code":None}
    try:
        import importlib.util
        p=Path(__file__).with_name("failure_observer.py")
        need(sha(p)=="1dd627bb7dcd85dbfbd414ec86327fa20fe166294d7e6480a96d3e2633d8357b","observer_material_identity")
        spec=importlib.util.spec_from_file_location("cfg_failure_observer",p)
        observer=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(observer)
        return observer.observe(scratch,guard.records.get("prove-sidecars"))
    except Exception:
        # Telemetry must not mask the original child failure or infer success.
        return withheld

def main():
    ap=argparse.ArgumentParser()
    for k in ("source","materials","scratch","evidence"):ap.add_argument("--"+k,type=Path,required=True)
    a=ap.parse_args();src,mat,s,out=(x.resolve() for x in (a.source,a.materials,a.scratch,a.evidence))
    need(not any(x==y or x in y.parents or y in x.parents for i,x in enumerate((src,mat,s,out)) for y in (src,mat,s,out)[i+1:]),"overlapping_roots")
    need(src.is_dir() and mat.is_dir(),"input_dirs");s.mkdir(exist_ok=False);out.mkdir(exist_ok=False)
    report={"schema":1,"experiment":"fresh_mixed_control_sidecars","status":"not_verified","compiled_source_ref":BASE,"compiled_source_tree":TREE,"wasm_sha256":WASM}
    guard=None;good=False
    try:
        guard=Guard(s,src,mat,out)
        perform(src,mat,s,out,guard,report)
        report["status"]="verified_fresh_snapshot_two_exports";good=True
    except BaseException as err:
        # No exception string, original log, source, path or binary is published.
        report["failure"]={"reason":str(err) if type(err) is Refused else type(err).__name__,
                           "stage":guard.stage if guard else "guard_setup"}
        diagnostic=failure_diagnostic(guard,s,err,good)
        if diagnostic is not None: report["sidecar_failure_diagnostic"]=diagnostic
    finally:
        if guard:
            report.update(steps=guard.records,peak_scratch_bytes=guard.peak,peak_filesystem_growth_bytes=guard.peak_growth,min_free_bytes=guard.disk,min_available_ram=guard.ram,oom_initial=list(guard.events),oom_last=list(guard.events_last))
        raw=json.dumps(report,sort_keys=True,indent=2).encode()+b"\n"
        need(len(raw)<=64*1024,"public_receipt_limit") # max 8MiB allowed; only one compact JSON
        (out/"receipt.json").write_bytes(raw)
        public={k:report[k] for k in ("status","failure","exports","ordinary","compiler_sha256","reference_tree_sha256",
                                       "proof_receipt_sha256","ordinary_receipt_sha256","generated_file_count","sidecar_failure_diagnostic") if k in report}
        public["receipt_sha256"]=digest(raw);print("F_CFG_FINAL "+json.dumps(public,sort_keys=True))
    return 0 if good else 1
if __name__=="__main__":
    try:raise SystemExit(main())
    except (OSError,ValueError,Refused):raise SystemExit("mixed-CFG runner refused")
