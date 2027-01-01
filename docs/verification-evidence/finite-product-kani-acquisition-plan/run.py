"""NEW finite-product acquisition-only private runner.

No Kani, Rust, cargo, rustup, compiler or archive-member execution; no
extraction, optional manifest fetch, external scripts or subprocess.
Actual use requires separately approved exact material/activation. The
provider outer timeout and standard acquisition-only guard are prerequisite.
"""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import signal
import stat
import sys
import time

FILES = {"README.md","guard.py","inventory.py","transport.py","controls.py","run.py"}
MODULES = ("guard","inventory","transport","controls")
ROOT = Path(__file__).absolute().parent
CAPS = (300,300,120)
TOTAL = 1020

class Stop(Exception):
    pass

def fail(code):
    raise Stop(code)

def h(data):
    return hashlib.sha256(data).hexdigest()

def compact(data):
    return (json.dumps(data, sort_keys=True, separators=(",",":"), ensure_ascii=True) + "\n").encode("ascii")

def unique(pairs):
    d = {}
    for k,v in pairs:
        if k in d:
            fail("material_duplicate_key")
        d[k] = v
    return d

def regular(path, size_max):
    st = path.lstat()
    if path.resolve(strict=True) != path.absolute() or not stat.S_ISREG(st.st_mode) or st.st_nlink != 1 or not 0 < st.st_size <= size_max:
        fail("material_file_identity")
    return st

def identity(st):
    return st.st_dev,st.st_ino,st.st_size,st.st_mtime_ns,st.st_nlink

def tiny_file(path, cap):
    before = regular(path, cap)
    data = path.read_bytes()
    if not 0 < len(data) <= cap or len(data) != before.st_size or identity(path.lstat()) != identity(before):
        fail("material_readback")
    return data

def material(core_sha):
    if not re.fullmatch(r"[0-9a-f]{64}",core_sha):
        fail("material_digest_shape")
    if ROOT.resolve(strict=True) != ROOT or set(p.name for p in ROOT.iterdir()) != FILES | {"material-core.json"}:
        fail("material_inventory")
    raw = tiny_file(ROOT/"material-core.json",8192)
    if h(raw) != core_sha:
        fail("material_manifest_identity")
    obj = json.loads(raw, object_pairs_hook=unique)
    if type(obj) is not dict or set(obj) != FILES or raw != compact(obj):
        fail("material_manifest_shape")
    for name,digest in obj.items():
        if type(digest) is not str or not re.fullmatch(r"[0-9a-f]{64}",digest) or h(tiny_file(ROOT/name,65536)) != digest:
            fail("material_member_identity")
    return obj

def imports(core_sha):
    if not __debug__ or sys.flags.optimize != 0 or not sys.flags.isolated or not sys.flags.no_site or not sys.dont_write_bytecode:
        fail("python_isolation")
    material(core_sha)
    loaded={}
    for name in MODULES:
        q=ROOT/(name+".py")
        if name in sys.modules:
            fail("module_shadow")
        spec=importlib.util.spec_from_file_location(name,q)
        if spec is None or spec.loader is None or Path(spec.origin).absolute()!=q:
            fail("module_origin")
        module=importlib.util.module_from_spec(spec)
        sys.modules[name]=module
        spec.loader.exec_module(module)
        if sys.modules.get(name) is not module or Path(module.__file__).resolve(strict=True)!=q or module.__spec__.origin!=str(q):
            fail("module_origin")
        loaded[name]=module
    material(core_sha)
    return loaded

def number_env(name,limit):
    text=os.environ.get(name,"")
    if not re.fullmatch(r"[1-9][0-9]{0,19}",text):
        fail("provider_identity")
    n=int(text)
    if n > limit:
        fail("provider_identity")
    return n

def provider():
    head=os.environ.get("GITHUB_SHA","")
    if not re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})",head):
        fail("provider_identity")
    return {
        "head":head,
        "run_id":number_env("GITHUB_RUN_ID",2**64-1),
        "attempt":number_env("GITHUB_RUN_ATTEMPT",2**31-1),
    }

def start_deadline():
    start=number_env("IGATA_ACQ_START_NS",2**64-1)
    now=time.monotonic_ns()
    if not 0 < start <= now or now-start >= TOTAL*10**9:
        fail("global_deadline")
    return start/10**9+TOTAL

def fresh_scratch(path):
    p=Path(path)
    rt=Path(os.environ.get("RUNNER_TEMP",""))
    if not p.is_absolute() or not rt.is_absolute() or p.parent != rt or p.name!="finite-product-kani-acquisition-scratch" or rt.resolve(strict=True)!=rt:
        fail("scratch_identity")
    p.mkdir(mode=0o700,exist_ok=False)
    if p.resolve(strict=True)!=p or any(p.iterdir()):
        fail("scratch_identity")
    return p

def alarm(_sig,_frame):
    fail("phase_deadline")

class Phase:
    def __init__(self,g,inv,cap,reserve):
        self.g=g;self.inv=inv;self.cap=cap;self.reserve=reserve
    def __enter__(self):
        self.g.check()
        now=time.monotonic()
        if not self.inv.budget_ok(self.g.deadline-now,self.cap,self.reserve):
            fail("phase_budget")
        self.end=now+self.cap
        previous=signal.getitimer(signal.ITIMER_REAL)
        if previous!=(0.0,0.0):
            fail("timer_state")
        self.old=signal.signal(signal.SIGALRM,alarm)
        signal.setitimer(signal.ITIMER_REAL,self.cap)
        return self.check
    def check(self):
        self.g.check()
        remaining=min(self.end,self.g.deadline)-time.monotonic()
        if remaining<=0:
            fail("phase_deadline")
        return remaining
    def __exit__(self,kind,val,tb):
        try:
            if kind is None:
                self.check()
        finally:
            signal.setitimer(signal.ITIMER_REAL,0)
            signal.signal(signal.SIGALRM,self.old)
        return False

def file_sha(f,expected,check,python_diag=None):
    if python_diag is not None:
        python_diag["operation"]="seek"
    f.seek(0)
    total=0
    if python_diag is not None:
        python_diag["operation"]="hash_init"
    dig=hashlib.sha256()
    while True:
        if python_diag is not None:
            python_diag["operation"]="guard"
        check()
        if python_diag is not None:
            python_diag["operation"]="read"
        b=f.read(min(65536,expected-total+1))
        if not b:
            break
        total+=len(b)
        if total>expected:
            fail("archive_readback_size")
        if python_diag is not None:
            python_diag["operation"]="hash_update"
        dig.update(b)
    if python_diag is not None:
        python_diag["operation"]="guard"
    check()
    if python_diag is not None:
        python_diag["operation"]="readback"
    if total!=expected:
        fail("archive_readback_size")
    if python_diag is not None:
        python_diag["operation"]="hash_finalize"
    return dig.hexdigest()

def archive_identity(path, st, trans):
    q=path.lstat()
    if not trans.same_regular(st) or not trans.same_regular(q) or path.resolve(strict=True)!=path or identity(st)!=identity(q):
        fail("archive_readback_identity")
    return identity(st)

def inspect_archive(path,inv,trans,check):
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW)
    with os.fdopen(fd,"rb") as f:
        before=archive_identity(path,os.fstat(f.fileno()),trans)
        if file_sha(f,trans.EXPECTED_BYTES,check)!=trans.EXPECTED_SHA:
            fail("archive_readback_digest")
        f.seek(0)
        r=inv.inventory(f,check)
        if file_sha(f,trans.EXPECTED_BYTES,check)!=trans.EXPECTED_SHA:
            fail("archive_readback_digest")
        if archive_identity(path,os.fstat(f.fileno()),trans)!=before:
            fail("archive_readback_identity")
        return r

PYTHON_SLOTS=("python","http_client","ssl","_ssl","hashlib","_hashlib","zlib")
PYTHON_OPERATIONS=("import","platform","attribute","resolve","prefix_attribute","prefix_resolve","guard","containment","stat","bound","open","seek","hash_init","read","hash_update","readback","hash_finalize","fstat","close","recheck","record","digest")

def python_mark(diag,slot,operation):
    diag["slot"]=slot
    diag["operation"]=operation

def python_file(diag,slot,owner,attribute):
    python_mark(diag,slot,"attribute")
    try:
        value=getattr(owner,attribute)
    except AttributeError as exc:
        if type(exc) is AttributeError:
            fail("python_identity_attribute_absent")
        raise
    if value is None or (type(value) is str and not value):
        fail("python_identity_attribute_absent")
    diag["operation"]="resolve"
    return Path(value).resolve(strict=True)

def actual_tool_observation(check,python_diag):
    # Scoped observation of the active stdlib interpreter binary and selected
    # module implementation bytes, not full OS/SSL/Rust toolchain authenticity.
    python_mark(python_diag,"http_client","import")
    import http.client
    python_mark(python_diag,"ssl","import")
    import ssl
    python_mark(python_diag,"zlib","import")
    import zlib
    python_mark(python_diag,"_ssl","import")
    import _ssl
    python_mark(python_diag,"_hashlib","import")
    import _hashlib
    python_mark(python_diag,"hashlib","import")
    import hashlib
    python_mark(python_diag,None,"platform")
    if sys.implementation.name!="cpython" or sys.platform!="linux":
        fail("python_platform")
    modules={
        "python":python_file(python_diag,"python",sys,"executable"),
        "http_client":python_file(python_diag,"http_client",http.client,"__file__"),
        "ssl":python_file(python_diag,"ssl",ssl,"__file__"),
        "_ssl":python_file(python_diag,"_ssl",_ssl,"__file__"),
        "hashlib":python_file(python_diag,"hashlib",hashlib,"__file__"),
        "_hashlib":python_file(python_diag,"_hashlib",_hashlib,"__file__"),
        "zlib":python_file(python_diag,"zlib",zlib,"__file__"),
    }
    python_mark(python_diag,None,"prefix_attribute")
    prefix=sys.base_prefix
    python_diag["operation"]="prefix_resolve"
    base=Path(prefix).resolve(strict=True)
    entries=[]
    for name,path in sorted(modules.items()):
        python_mark(python_diag,name,"guard")
        check()
        python_diag["operation"]="containment"
        if not path.is_relative_to(base):
            fail("python_module_origin")
        python_diag["operation"]="stat"
        st=path.stat()
        python_diag["operation"]="bound"
        if not stat.S_ISREG(st.st_mode) or not 0<st.st_size<=64*1024**2:
            fail("python_module_bound")
        python_diag["operation"]="open"
        with path.open("rb") as f:
            digest=file_sha(f,st.st_size,check,python_diag)
            python_diag["operation"]="fstat"
            if identity(os.fstat(f.fileno()))!=identity(st):
                fail("python_module_identity")
            python_diag["operation"]="close"
        python_diag["operation"]="recheck"
        if identity(path.stat())!=identity(st):
            fail("python_module_identity")
        python_diag["operation"]="record"
        entries.append([name,st.st_size,digest])
    python_mark(python_diag,None,"digest")
    observed={
        "cpython_version":[sys.version_info.major,sys.version_info.minor,sys.version_info.micro],
        "selected_implementation_digest":h(compact(entries)),
    }
    python_mark(python_diag,None,None)
    return observed

def write_receipt(path,data):
    if not 0<len(data)<=8192:
        fail("receipt_bound")
    fd=os.open(path,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o600)
    with os.fdopen(fd,"wb") as f:
        if f.write(data)!=len(data):
            fail("receipt_write")
        f.flush();os.fsync(f.fileno())
        st=os.fstat(f.fileno())
    dirfd=os.open(path.parent,os.O_RDONLY|os.O_DIRECTORY)
    try:os.fsync(dirfd)
    finally:os.close(dirfd)
    if not stat.S_ISREG(st.st_mode) or st.st_nlink!=1 or st.st_size!=len(data):
        fail("receipt_identity")
    if tiny_file(path,8192)!=data or identity(path.lstat())!=identity(st):
        fail("receipt_readback")
    return {"bytes":len(data),"sha256":h(data),"exact_readback":True}

def main():
    stage="initial"
    substage=None
    guard=None
    python_diag={"slot":None,"operation":None}
    result=None
    try:
        if len(sys.argv)!=3:
            fail("arguments")
        deadline=start_deadline()
        who=provider()
        core=sys.argv[2]
        modules=imports(core)
        inv,trans,controls,guard=(modules[x] for x in ("inventory","transport","controls","guard"))
        scratch=fresh_scratch(sys.argv[1])
        g=guard.Guard(scratch)
        g.deadline=min(g.deadline,deadline)
        g.check()
        stage="synthetic_preflight"
        substage="controls_run"
        synthetic=controls.run()
        substage="controls_inventory"
        if synthetic!={"synthetic_shape_controls":17,"synthetic_refusals":57,"acquisition_invocations":0,"proof_credit":0}:
            fail("synthetic_inventory")
        substage="material_before_tool"
        material(core)
        substage="guard_before_tool"
        g.check()
        substage="selected_python_observation"
        tools=actual_tool_observation(g.check,python_diag)
        substage="material_after_tool"
        material(core)
        substage="guard_after_tool"
        g.check()
        substage="preflight_marker"
        print("IGATA_FINITE_ACQ_PREFLIGHT "+compact({"synthetic":synthetic,"local_executed":False,"proof_credit":0}).decode().rstrip("\n"),flush=True)
        # Ordinary checkout preceded guard baseline; first workflow step's
        # absolute clock still covers checkout/preflight and all below.
        stage="asset_fetch"
        substage=None
        archive=scratch/"archive.bin"
        with Phase(g,inv,300,420) as check:
            downloaded=trans.fetch_archive(archive,check)
        stage="archive_inventory"
        with Phase(g,inv,300,120) as check:
            observed=inspect_archive(archive,inv,trans,check)
        result={"download":downloaded,"inventory":observed}
        if observed["recorded_toolchain"]["known_shape"] is not True or observed["recorded_rustc"]["known_shape"] is not True or observed["prereg_toolchain_match"] is not True:
            fail("recorded_version_unqualified")
        stage="receipt"
        with Phase(g,inv,120,0) as check:
            if actual_tool_observation(check,python_diag)!=tools:
                fail("python_tool_drift")
            candidate={
                "scope":"acquisition_metadata_only",
                "status":"candidate_metadata_complete_provisional",
                "provider":who,
                "material_core_sha256":core,
                "download":downloaded,
                "inventory":observed,
                "selected_python_observation":tools,
                "resource":g.snapshot(),
                "optional_rust_manifest_fetched":False,
                "archive_extracted":False,
                "kani_executed":False,
                "toolchain_installed":False,
                "proof_credit":0,
                "negative_eligible":False,
            }
            receipt=write_receipt(scratch/"receipt.json",compact(candidate))
            material(core)
            if actual_tool_observation(check,python_diag)!=tools:
                fail("python_tool_drift")
            final_resource=g.snapshot()
            check()
        # Only this last fixed scope marker and actual provider terminal
        # success can qualify the acquisition-only metadata. No Kani/proof/
        # installed toolchain credit, even if it passes.
        marker={
            "status":"acquisition_metadata_complete","provider":who,
            "material_core_sha256":core,"receipt":receipt,
            "download":downloaded,"inventory":observed,
            "final_resource":final_resource,
            "optional_rust_manifest_fetched":False,"archive_extracted":False,
            "kani_executed":False,"toolchain_installed":False,
            "proof_credit":0,"negative_eligible":False,
        }
        print("IGATA_FINITE_ACQ_COMPLETE "+compact(marker).decode().rstrip("\n"),flush=True)
        return 0
    except Exception as exc:
        # Only fixed stage labels and fixed internal class/code allowlist;
        # never any arbitrary remote/OS/library exception text or paths.
        reason="operation_unqualified"
        if guard is not None and type(exc) is guard.Stop and exc.args==("resource_or_deadline",):
            reason="resource_or_deadline"
        elif (type(exc) is Stop or type(exc).__name__=="Refuse" and type(exc).__module__=="inventory") and len(exc.args)==1 and type(exc.args[0]) is str and re.fullmatch(r"[a-z0-9_]{1,80}",exc.args[0]):
            reason=exc.args[0]
        print("IGATA_FINITE_ACQ_INCOMPLETE "+compact({
            "status":"acquisition_metadata_incomplete","stage":stage,"substage":substage,"reason":reason,
            "python_slot":python_diag["slot"] if python_diag["slot"] in PYTHON_SLOTS else None,
            "python_operation":python_diag["operation"] if python_diag["operation"] in PYTHON_OPERATIONS else None,
            "partial_qualified_fields":result,"proof_credit":0,
            "archive_extracted":False,"kani_executed":False,"toolchain_installed":False,
            "negative_eligible":False,
        }).decode().rstrip("\n"),flush=True)
        return 1

if __name__=="__main__":
    sys.exit(main())
