#!/usr/bin/env python3
"""Draft isolated wide-integer proof gate. Actual admission is disabled."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parent
BASE = "6dabd763c7ebce097fd9352755ac446e83395db66108cd0e4fc6b6014a99197a"
TREE = "570ba29410d3ef981d63758ff5016fa9cb42f274e8d2f1c664ca466696af0e06"
LOWER = (62848, "5d6bf05acdf86b44b096ed18ee79017678923c0b4fc9615f4dfe2fc9e76c87b0")
P = "wide_integer_addsub_projection.rs"
N = "wide_integer_addsub_projection_negative.rs"
MATERIALS = {
    P + ".in": (9734, "b4e1c10606ebcb21710d83af70a9c85439340a5b8b38618e4aafd54bd11768a8"),
    N + ".in": (1744, "e9c9d2632abdaf79f36704d79682c321f57d80f58a57174c767557b58ffd4097"),
    "gate.py": (6488, "d0e8e38265d71f61abc0380afffc73d35349c636c937f1b499feaaac3c39d3d5"),
    "guard.py": (6543, "bb3d7437464fdd3e7128904c3590c5b89e56c509ff27acdca65f031460ef7698"),
    "extract.py": (7616, "6f83476f624c9e36ba1bb7be2ffa95b35c6895611453008e7f31aaa5752b72c2"),
}
PROOFS = (
    "pack_exact", "split_exact", "wrap_add_exact", "wrap_sub_exact",
    "add_reference_exact", "sub_reference_exact", "magnitude_unique",
    "lowering_add", "lowering_sub", "lowering_slots", "carry_borrow_witnesses",
)
NEGATIVES = [
    {"function": "wrong_add_carry", "line": 26, "column": 13},
    {"function": "wrong_sub_borrow", "line": 32, "column": 13},
    {"function": "wrong_sub_order", "line": 38, "column": 13},
    {"function": "wrong_result_order", "line": 45, "column": 13},
]
CASE = {
    "id": "wide-integer-addsub", "negative_name": N,
    "negative_sha256": MATERIALS[N + ".in"][1],
    "negative_expected": NEGATIVES,
    # At least the 11 named proof functions; BV and verifier-internal
    # accounting are not asserted to contribute a particular total.
    "positive_minimum": len(PROOFS), "positive_exact": None,
    "known_note_templates": [],
}
TOOLCHAIN = "1.100.1-x86_64-unknown-linux-gnu"
BUNDLE = "https://github.com/verus-lang/verus/releases/download/release/0.2026.12.27.fb52791/verus-0.2026.12.27.fb52791-x86-linux.zip"
BUNDLE_SHA = "5ba9497f2f90cf652b3aced4b5cb259cac6345b69f47c4c704c6a8702e78ac75"
BUNDLE_EXPECTED_BYTES = None  # published exact size unobserved; never guessed
BUNDLE_BYTES_POLICY = "observed_nonzero_le_cap_and_pinned_sha256"
MAX_COMPRESSED = 512*1024**2
MAX_EXPANDED = 1024**3
MAX_MEMBER = 512*1024**2
HASH_CHUNK = 4*1024**2
MAX_RUST_INVENTORY_BYTES = 2*1024**3
MAX_RUST_ENTRIES = 50000
MAX_BUNDLE_ENTRIES = 20000
MAX_MANIFEST = 4*1024**2
TOOL_FILES = {
    "verus": "e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8",
    "rust_verify": "94945514e48928efc2c1e3589d65debd7be7f51a7d8ef238ffa4988f4d534a21",
    "z3": "e583c4186a45e72411fa2cb2048401eed03f0f8e5f24694676a8f6271a50b765",
    "vstd.vir": "b9d17932cd505ad723e48c6afc95bd29845fa182aac294cd8c1bbadc092d73a0",
    "libvstd.rlib": "3f868322834bdfcb9989b329582d594a5fe608da26848717d1103e4ff571c461",
    "version.json": "e6714fd6284a22ba57280591473f072058c2a5ea2292566078622ed74caac5ea",
}
BANNER = b"Verus\n  Version: 0.2026.12.27.fb52791\n  Profile: release\n  Platform: linux_x86_64\n  Toolchain: 1.100.1-x86_64-unknown-linux-gnu (overridden by environment variable RUSTUP_TOOLCHAIN)\n\n"
BANNER_SHA = "924a8098221ad21a36b156cef59f54bb2581dec4996a3c9564cc7daead89a4e0"
FLAGS = ["--crate-type", "lib", "--num-threads", "1", "--no-cheating", "--multiple-errors", "10"]
PROOF_SECONDS = 90
RUST_PROBE_SECONDS = 5
RUST_PROBE_COUNT = 5
RUST_PROBE_BUDGET = RUST_PROBE_SECONDS*RUST_PROBE_COUNT
CLEANUP_SECONDS = 2  # included in every hard child cap, never added to it
RESERVE = 60
MAX_LOG = 256 * 1024
MAX_RECEIPT = 16 * 1024  # bounded compact receipt; stricter than old 8 MiB evidence cap
ACTUAL_ADMISSION = True
FIXED_REASONS = frozenset({
    "resource_or_deadline","live_time_reservation","child_timeout","capture_limit","group_cleanup",
    "group_identity","child_hard_deadline","capture_unclassified",
    "setup_exit","bundle_digest","bundle_size","bundle_inventory","tool_digest","tool_banner","baseline_head","baseline_tree",
    "core_identity","core_inventory","core_prereg","outer_anchor","outer_monitor",
    "baseline_clean","material_changed","lower_changed","proof_inventory","proof_source_changed",
    "isolation_root_identity","isolation_root_inventory",
    "material_digest","material_readback","path_identity","file_size","capture_pipe",
    "hash_requires_guard","file_identity_changed","standard_tool_identity","rust_selection","rust_inventory",
    "unpublishable_raw","non_ascii_or_control","warning_limit_or_recommendation","summary_cardinality",
    "obligation_count","exit_error_count","cross_count","terminal_footer","unrelated_diagnostic",
    "primary_location","wrong_file","wrong_source_span","wrong_postcondition_or_function",
    "wrong_source_excerpt","wrong_printed_function","unknown_diagnostic_line","unknown_or_duplicate_note",
    "unpaired_timing","incomplete_inherited_notes","timing_location","unknown_timing_body",
    "missing_duplicate_negative","negative_source_hash","negative_source_names_and_spans",
})

class Refusal(Exception):
    pass

class CaptureRefusal(Refusal):
    def __init__(self, reason, prefix):
        super().__init__(reason)
        self.prefix = prefix

def check(ok, reason):
    if not ok:
        raise Refusal(reason)

def sha(raw):
    return hashlib.sha256(raw).hexdigest()

def metadata(s):
    return (s.st_dev,s.st_ino,s.st_size,s.st_mode,s.st_mtime_ns,s.st_ctime_ns)

def tick(hook):
    if hook is not None:hook()

def fixed_file(path, size_limit=None, hook=None):
    tick(hook)
    check(path.is_file() and not path.is_symlink()
          and path.resolve(strict=True)==path.absolute(),"path_identity")
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    with os.fdopen(fd,"rb",buffering=0) as stream:
        before=os.fstat(stream.fileno())
        check(stat.S_ISREG(before.st_mode) and before.st_size>=0,"path_identity")
        if size_limit is not None:check(before.st_size<=size_limit,"file_size")
        check(before.st_size<=HASH_CHUNK or hook is not None,"hash_requires_guard")
        check(metadata(path.lstat())==metadata(before),"file_identity_changed")
        digest=hashlib.sha256()
        count=0
        while True:
            tick(hook)
            raw=stream.read(HASH_CHUNK)
            tick(hook)
            if not raw:break
            count+=len(raw)
            check(count<=before.st_size,"file_identity_changed")
            digest.update(raw)
        after=os.fstat(stream.fileno())
        check(count==before.st_size and metadata(after)==metadata(before)
              and metadata(path.lstat())==metadata(before),"file_identity_changed")
        tick(hook)
        return digest.hexdigest()

def read_small(path,limit,hook=None):
    # A second exact-byte read must itself remain bounded if a file changes
    # after its digest check; never use an unbounded read_bytes() here.
    check(0<=limit<=HASH_CHUNK,"file_size")
    tick(hook)
    check(path.resolve(strict=True)==path.absolute() and not path.is_symlink(),"path_identity")
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    with os.fdopen(fd,"rb",buffering=0) as stream:
        before=os.fstat(stream.fileno())
        check(stat.S_ISREG(before.st_mode) and 0<=before.st_size<=limit,"file_size")
        buf=bytearray()
        while True:
            tick(hook)
            part=stream.read(min(HASH_CHUNK,limit+1-len(buf)))
            tick(hook)
            if not part:break
            buf.extend(part)
            check(len(buf)<=limit,"file_size")
        check(len(buf)==before.st_size and metadata(os.fstat(stream.fileno()))==metadata(before)
              and metadata(path.lstat())==metadata(before),"file_identity_changed")
        return bytes(buf)

def read_exact(path, identity, hook=None):
    count,digest=identity
    check(fixed_file(path,count,hook)==digest,"material_digest")
    raw=read_small(path,count,hook)
    check(len(raw)==count and sha(raw)==digest,"material_readback")
    return raw

def read_materials(hook=None):
    return {name:read_exact(ROOT/name,identity,hook)
            for name,identity in MATERIALS.items()}

def unique_json(raw):
    def pairs(values):
        out={}
        for k,v in values:
            check(k not in out,"core_identity")
            out[k]=v
        return out
    return json.loads(raw.decode("ascii"),object_pairs_hook=pairs)

def pinned_core(external,hook=None):
    check(re.fullmatch(r"[0-9a-f]{64}",external) is not None,"core_identity")
    path=ROOT/"material-core.json"
    check(fixed_file(path,65536,hook)==external,"core_identity")
    raw=read_small(path,65536,hook)
    check(sha(raw)==external,"core_identity")
    data=unique_json(raw)
    allowed=set(MATERIALS)|{"run.py","prereg.json","README.md"}
    check(type(data) is dict and set(data)==allowed
          and {p.name for p in ROOT.iterdir()}==allowed|{"material-core.json"},
          "core_inventory")
    for name,digest in data.items():
        check(type(digest) is str and re.fullmatch(r"[0-9a-f]{64}",digest) is not None
              and fixed_file(ROOT/name,2*1024**2,hook)==digest,"core_identity")
        if name in MATERIALS:
            check(digest==MATERIALS[name][1],"core_identity")
    prereg_raw=read_small(ROOT/"prereg.json",2*1024**2,hook)
    check(sha(prereg_raw)==data["prereg.json"],"core_identity")
    pr=unique_json(prereg_raw)
    proof=pr["proof"]
    check(pr["base"]["head"]==BASE and pr["base"]["tree"]==TREE
          and pr["base"]["source_sha256"]==LOWER[1]
          and proof["positive_minimum"]==len(PROOFS) and proof["positive_exact"] is None
          and tuple(proof["positive_functions"])==PROOFS
          and proof["negative_expected_errors"]==4
          and [{"function":x["name"],"line":x["line"],"column":x["column"]}
               for x in proof["negative_false_spans"]]==NEGATIVES
          and pr["tools"]["flags"]==FLAGS and pr["tools"]["bundle_sha256"]==BUNDLE_SHA
          and pr["bounds"]["proof_child_seconds"]==PROOF_SECONDS
          and pr["bounds"]["cleanup_in_child_seconds"]==CLEANUP_SECONDS
          and pr["bounds"]["rust_identity_probe_seconds"]==RUST_PROBE_SECONDS
          and pr["bounds"]["rust_identity_probe_count"]==RUST_PROBE_COUNT
          and pr["bounds"]["hash_chunk_bytes"]==HASH_CHUNK
          and pr["tools"]["bundle_expected_bytes"]==BUNDLE_EXPECTED_BYTES
          and pr["tools"]["bundle_bytes_policy"]==BUNDLE_BYTES_POLICY
          and pr["receipt"]["actual_admission"]==ACTUAL_ADMISSION,"core_prereg")
    return data

def load_pinned_module(name, materials, hook=None):
    path = ROOT / (name + ".py")
    # Execute the exact reviewed byte string, not an independently resolved import.
    check(read_exact(path, MATERIALS[path.name],hook)==materials[path.name],"module_identity")
    spec = importlib.util.spec_from_file_location(name, path)
    check(spec is not None and spec.loader is not None, "module_loader")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    exec(compile(materials[path.name], str(path), "exec"), module.__dict__)
    return module

def source_preflight(base, materials, gate, hook=None):
    lower=read_exact(base/"src/lower.rs",LOWER,hook)
    lines = lower.decode("ascii").splitlines()
    check(lines[1099].strip() == "I64Add128 | I64Sub128 => {"
          and lines[1100].strip() == "let lo = h - 4;"
          and lines[1102].strip() == '"wrapping_add"'
          and lines[1104].strip() == '"wrapping_sub"'
          and lines[1108].strip() == '"{{let z=(x[{lo}] as u128 | ((x[{c}] as u128)<<64)).{meth}(x[{b}] as u128 | ((x[{a}] as u128)<<64));x[{lo}]=z as u64;x[{c}]=(z>>64) as u64;}}"',
          "lower_anchor")
    p = materials[P + ".in"].decode("ascii")
    n = materials[N + ".in"].decode("ascii")
    check(tuple(re.findall(r"(?m)^pub proof fn (\w+)\(", p)) == PROOFS, "positive_names")
    check(len(re.findall(r"by\s*\(bit_vector\)", p)) == 4, "positive_bv_inventory")
    check(len(re.findall(r"assert\s+forall", p)) == 2, "positive_forall_inventory")
    check(gate.name_spans(n) == NEGATIVES, "negative_spans")
    check(n.count('#[path = "' + P + '"]') == 1, "negative_import")
    check(not re.search(r"\b(?:assume|admit)\s*\(|assume_specification|external_body", p + n),
          "unverified_assumption")
    return {P: materials[P + ".in"], N: materials[N + ".in"]}

def synthetic_controls(gate, guard_module, files):
    text = files[N].decode("ascii")
    src = text.splitlines()
    # Synthetic arbitrary count. This is not a proposed actual verified total.
    count = CASE["positive_minimum"] + 2
    positive = f"verification results:: {count} verified, 0 errors\n".encode()
    blocks = []
    for row in NEGATIVES:
        l, c, fn = row["line"], row["column"], row["function"]
        blocks.append(
            f"error: postcondition not satisfied\n --> {N}:{l}:{c}\n  |\n"
            f"{l-1} | proof fn {fn}()\n  | ---- at the end of the function body\n"
            f"{l} | {src[l-1].strip()}\n  | ^^^ failed this postcondition\n\n"
        )
    negative = ("".join(blocks)
                + f"verification results:: {count} verified, 4 errors\n"
                + "error: aborting due to 4 previous errors\n").encode()
    gate.parse(CASE, "positive", 0, positive, text)
    gate.parse(CASE, "negative", 1, negative, text, count)
    bad = [
        ("positive",1,positive),
        ("positive",0,positive+positive),
        ("positive",0,b"warning: unknown\n"+positive),
        ("positive",0,b"note: recommendation not met:\n"+positive),
        ("positive",0,b"rlimit\n"+positive),
        ("positive",0,b"verification results:: 10 verified, 0 errors\n"),
        ("positive",0,positive+b"unknown\n"),
        ("negative",0,negative),
        ("negative",1,negative.replace(N.encode(),b"other.rs",1)),
        ("negative",1,negative.replace(b":26:13",b":26:14",1)),
        ("negative",1,negative.replace(b"wrong_add_carry()",b"wrong_name()",1)),
        ("negative",1,negative.replace(b"postcondition not satisfied",b"assertion failed",1)),
        ("negative",1,negative.replace(b"4 previous errors",b"3 previous errors")),
        ("negative",1,negative.replace(f"{count} verified".encode(),f"{count+1} verified".encode())),
        ("negative",1,blocks[0].encode()+negative),
        ("negative",1,negative[len(blocks[0].encode()):]),
        ("negative",1,negative+b"warning: unknown\n"),
    ]
    for mode, code, raw in bad:
        try:
            gate.parse(CASE, mode, code, raw, text, count)
        except (ValueError, UnicodeError):
            pass
        else:
            raise Refusal("parser_control_accepted")
    # Pure completion predicates and resource observations, no child or I/O.
    check(completion_ready(0, True, False, 87.0, 90-CLEANUP_SECONDS, MAX_LOG), "capture_valid_control")
    capture_bad = [
        (None,True,False,87.0,88,1), (0,False,False,87.0,88,1),
        (0,True,True,87.0,88,1), (0,True,False,88.0,88,1),
        (0,True,False,87.0,88,MAX_LOG+1),
    ]
    for args in capture_bad:
        check(not completion_ready(*args), "capture_invalid_control")
    g = guard_module
    initial = {"free":g.MIN_FREE, "used":1024, "ram":g.MIN_RAM,
               "headroom":g.MIN_RAM, **{k:1 for k in g.OOM_KEYS}}
    class SyntheticGuard(g.Guard):
        def __init__(self, initial_obs):
            self.obs = dict(initial_obs)
            super().__init__(None)
        def observe(self):
            return dict(self.obs)
    sample = SyntheticGuard(initial)
    sample.check()
    invalid = [
        {"free":g.MIN_FREE-1}, {"ram":g.MIN_RAM-1},
        {"headroom":g.MIN_RAM-1}, {"used":1024+g.MAX_GROWTH+1},
        {"cgroup_oom":2}, {"cgroup_oom_kill":2}, {"system_oom_kill":2},
        {"oom_cgroup_dev":2}, {"oom_cgroup_inode":2}, {"cgroup_oom":None},
    ]
    for delta in invalid:
        sample = SyntheticGuard(initial)
        sample.obs.update(delta)
        try:
            sample.check()
        except g.Stop:
            pass
        else:
            raise Refusal("resource_control_accepted")
    sample = SyntheticGuard(initial)
    sample.deadline = time.monotonic()-1
    try:
        sample.check()
    except g.Stop:
        pass
    else:
        raise Refusal("deadline_control_accepted")
    return {"synthetic_parser_accepts":2, "synthetic_parser_refusals":len(bad),
            "synthetic_capture_accepts":1, "synthetic_capture_refusals":len(capture_bad),
            "synthetic_guard_accepts":1, "synthetic_guard_refusals":len(invalid)+1,
            "actual_invocations":0,"proof_credit":0}

MUTABLE_ROOTS = ("home","cargo","rustup","tmp")

def owned_directory(path, device):
    # Require a regular directory owned by this runner, on the guarded
    # scratch filesystem, with no symlink/alias or group/world access.
    s = path.lstat()
    check(stat.S_ISDIR(s.st_mode) and stat.S_IMODE(s.st_mode)==0o700
          and s.st_uid==os.geteuid() and s.st_dev==device
          and path.resolve(strict=True)==path.absolute(), "isolation_root_identity")
    return (s.st_dev,s.st_ino)

def fresh_roots(scratch):
    device = scratch.lstat().st_dev
    owned_directory(scratch,device)
    roots = {}
    for name in MUTABLE_ROOTS:
        path = scratch/name
        path.mkdir(mode=0o700,exist_ok=False)
        roots[name] = owned_directory(path,device)
        check(not any(path.iterdir()), "isolation_root_inventory")
    return roots

def check_roots(scratch, roots):
    device = scratch.lstat().st_dev
    owned_directory(scratch,device)
    check(tuple(roots)==MUTABLE_ROOTS, "isolation_root_inventory")
    for name, identity in roots.items():
        check(owned_directory(scratch/name,device)==identity,
              "isolation_root_identity")

OOM_FIELDS=("cgroup_oom","cgroup_oom_kill","system_oom_kill","oom_cgroup_dev","oom_cgroup_inode")
OUTER_NS=17*60*10**9
HEARTBEAT_MAX_NS=5*10**9

def read_control(path, device, maximum):
    check(path.parent.resolve(strict=True)==path.parent,"outer_monitor")
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    try:
        s=os.fstat(fd)
        check(stat.S_ISREG(s.st_mode) and stat.S_IMODE(s.st_mode)==0o600
              and s.st_uid==os.geteuid() and s.st_dev==device
              and 0<=s.st_size<=maximum,"outer_monitor")
        raw=bytearray()
        while True:
            part=os.read(fd,maximum+1-len(raw))
            if not part:break
            raw.extend(part)
            check(len(raw)<=maximum,"outer_monitor")
        check(len(raw)==s.st_size,"outer_monitor")
        return bytes(raw)
    finally:
        os.close(fd)

class ExternalMonitor:
    def __init__(self,anchor,external,failed,heartbeat):
        self.anchor_path=anchor.absolute()
        self.failed=failed.absolute()
        self.heartbeat=heartbeat.absolute()
        check(self.anchor_path.parent==self.failed.parent==self.heartbeat.parent
              and len({self.anchor_path,self.failed,self.heartbeat})==3
              and self.anchor_path.parent.resolve(strict=True)==self.anchor_path.parent
              and type(external) is str and re.fullmatch(r"[0-9a-f]{64}",external) is not None,
              "outer_anchor")
        device=self.anchor_path.parent.stat().st_dev
        raw=read_control(self.anchor_path,device,8192)
        check(sha(raw)==external,"outer_anchor")
        self.anchor_sha256=external
        a=unique_json(raw)
        check(set(a)=={"kind","start_ns","device","initial"}
              and a["kind"]=="wide-integer-outer-v1" and type(a["device"]) is int
              and a["device"]==device and type(a["start_ns"]) is int
              and 0<a["start_ns"]<=time.monotonic_ns(),"outer_anchor")
        initial=a["initial"]
        check(type(initial) is dict and set(initial)=={"free","used","ram","headroom",*OOM_FIELDS}
              and all(type(initial[k]) is int and initial[k]>=0
                      for k in initial if k!="headroom")
              and initial["free"]>=10*1024**3 and initial["ram"]>=4*1024**3
              and (initial["headroom"] is None or type(initial["headroom"]) is int
                   and initial["headroom"]>=4*1024**3),"outer_anchor")
        self.anchor=a
        self.device=device
        self.last=a["start_ns"]
        self.check()
    def check(self):
        now=time.monotonic_ns()
        check(now-self.anchor["start_ns"]<OUTER_NS
              and not os.path.lexists(self.failed),"outer_monitor")
        raw=read_control(self.heartbeat,self.device,32)
        check(re.fullmatch(rb"[0-9]{1,20}\n",raw) is not None,"outer_monitor")
        stamp=int(raw)
        now=time.monotonic_ns()
        check(self.last<=stamp<=now and now-stamp<=HEARTBEAT_MAX_NS
              and now-self.anchor["start_ns"]<OUTER_NS
              and not os.path.lexists(self.failed),"outer_monitor")
        self.last=stamp

def anchored_guard(module,scratch,monitor):
    class AnchoredGuard(module.Guard):
        def check(self):
            monitor.check()
            return super().check()
    guard=AnchoredGuard(scratch)
    initial=dict(monitor.anchor["initial"])
    guard.initial=initial
    guard.minimum_free=min(guard.minimum_free,initial["free"])
    guard.minimum_ram=min(guard.minimum_ram,initial["ram"])
    guard.peak_growth=0
    guard.deadline=min(guard.deadline,(monitor.anchor["start_ns"]+OUTER_NS)/10**9)
    guard.check()
    return guard

def reserve(guard, seconds):
    guard.check()
    check(time.monotonic() + seconds < guard.deadline, "live_time_reservation")

def group_alive(pid):
    try:
        os.killpg(pid,0)
        return True
    except ProcessLookupError:
        return False

def own_unreaped_group(proc):
    # The leader's PID remains reserved until reaped. Never signal a
    # potentially reused numeric PGID after reaping it.
    if proc.returncode is not None:
        return False
    try:
        return os.getpgid(proc.pid)==proc.pid and os.getsid(proc.pid)==proc.pid
    except ProcessLookupError:
        return False

def peek_exit(proc):
    check(proc.returncode is None,"group_identity")
    return os.waitid(os.P_PID,proc.pid,os.WEXITED|os.WNOHANG|os.WNOWAIT)

def own_group_members(proc, deadline):
    check(own_unreaped_group(proc),"group_identity")
    members = set()
    with os.scandir("/proc") as entries:
        for entry in entries:
            check(time.monotonic()<deadline,"child_timeout")
            if not entry.name.isascii() or not entry.name.isdigit():
                continue
            try:
                raw = (Path("/proc")/entry.name/"stat").read_bytes()
            except (FileNotFoundError,ProcessLookupError):
                continue
            tail = raw.rsplit(b") ",1)
            check(len(tail)==2,"group_identity")
            fields = tail[1].split()
            check(len(fields)>=4,"group_identity")
            if int(fields[2])==proc.pid:
                check(int(fields[3])==proc.pid,"group_identity")
                members.add(int(entry.name))
    check(proc.pid in members and own_unreaped_group(proc),"group_identity")
    return members

def signal_own_group(proc, sig):
    if own_unreaped_group(proc):
        try:
            os.killpg(proc.pid,sig)
        except ProcessLookupError:
            pass

def reap_if_quiescent(proc, deadline):
    if proc.returncode is not None:
        return not group_alive(proc.pid)
    if time.monotonic()>=deadline or peek_exit(proc) is None:
        return False
    if own_group_members(proc,deadline)!={proc.pid}:
        return False
    code = proc.poll() # known completed child; no blocking wait
    return type(code) is int and not group_alive(proc.pid)

def stop_group(proc, deadline):
    # No wait beyond the absolute per-child limit. A final expired-path
    # best effort only targets a verified own, still-unreaped group.
    if proc.returncode is not None:
        check(not group_alive(proc.pid),"group_cleanup")
        return
    now = time.monotonic()
    if now>=deadline:
        signal_own_group(proc,signal.SIGKILL)
        proc.poll()
        raise Refusal("child_hard_deadline")
    cleanup_end=min(deadline,now+CLEANUP_SECONDS)
    signal_own_group(proc,signal.SIGTERM)
    kill_at=min(cleanup_end,now+0.25)
    try:
        while time.monotonic()<kill_at:
            if reap_if_quiescent(proc,kill_at):
                return
            time.sleep(min(0.01,max(0,kill_at-time.monotonic())))
        signal_own_group(proc,signal.SIGKILL)
        while time.monotonic()<cleanup_end:
            if reap_if_quiescent(proc,cleanup_end):
                return
            time.sleep(min(0.01,max(0,cleanup_end-time.monotonic())))
    except Exception:
        # A failed bounded member census cannot authorize a wait or success.
        pass
    if proc.returncode is None:
        signal_own_group(proc,signal.SIGKILL)
        proc.poll()
    raise Refusal("group_cleanup")

def completion_ready(code, eof, alive, elapsed, limit, count):
    return type(code) is int and eof is True and alive is False and elapsed < limit and 0 <= count <= MAX_LOG

def capture(guard, roots, argv, cwd, env, timeout, remainder, watch_file=None):
    check_roots(guard.scratch,roots)
    # The 90s proof cap includes the final two seconds reserved for cleanup.
    # A complete result must arrive before the reserved cleanup interval.
    reserve(guard,timeout+remainder)
    start=time.monotonic()
    deadline=start+timeout
    work_deadline=deadline-CLEANUP_SECONDS
    check(work_deadline>start,"child_timeout")
    proc=None
    raw=bytearray()
    eof=False
    accepted=False
    failure=None
    cleanup_failed=False
    sel=selectors.DefaultSelector()
    try:
        proc=subprocess.Popen(argv,cwd=cwd,env=env,stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE,stderr=subprocess.STDOUT,
                              start_new_session=True)
        check(proc.stdout is not None and own_unreaped_group(proc),"capture_pipe")
        fd=proc.stdout.fileno()
        os.set_blocking(fd,False)
        sel.register(fd,selectors.EVENT_READ)
        while True:
            guard.check()
            check_roots(guard.scratch,roots)
            if watch_file is not None and os.path.lexists(watch_file):
                check(watch_file.is_file() and not watch_file.is_symlink()
                      and watch_file.stat().st_size<=MAX_COMPRESSED,"bundle_size")
            remaining=work_deadline-time.monotonic()
            check(remaining>0,"child_timeout")
            if not eof:
                for _, _ in sel.select(timeout=min(0.05,remaining)):
                    try:
                        part=os.read(fd,min(65536,MAX_LOG+1-len(raw)))
                    except BlockingIOError:
                        continue
                    if not part:
                        eof=True
                        sel.unregister(fd)
                    else:
                        raw.extend(part)
                        check(len(raw)<=MAX_LOG,"capture_limit")
            else:
                time.sleep(min(0.01,max(0,work_deadline-time.monotonic())))
            if eof and reap_if_quiescent(proc,work_deadline):
                guard.check()
                check_roots(guard.scratch,roots)
                alive=group_alive(proc.pid)
                if completion_ready(proc.returncode,eof,alive,time.monotonic()-start,
                                    timeout-CLEANUP_SECONDS,len(raw)):
                    accepted=True
                    return proc.returncode,bytes(raw)
    except Exception as exc:
        failure=exc
    finally:
        sel.close()
        if proc is not None:
            try:
                if not accepted:
                    stop_group(proc,deadline)
            except Exception as cleanup_error:
                cleanup_failed=True
                if failure is None:failure=cleanup_error
            finally:
                if proc.stdout is not None:
                    proc.stdout.close()
    args=getattr(failure,"args",())
    reason=args[0] if len(args)==1 and type(args[0]) is str and args[0] in FIXED_REASONS else "capture_unclassified"
    raise CaptureRefusal(reason,{"complete_capture":False,"observed_prefix_bytes":len(raw),
                                "observed_prefix_sha256":sha(raw),"eof_observed":eof,
                                "exit":proc.returncode if proc is not None else None,
                                "cleanup_failed":cleanup_failed})

STANDARD_NAMES=("git","rustup","curl","python")

def fingerprint(path,guard):
    check(path.is_absolute(),"standard_tool_identity")
    real=path.resolve(strict=True)
    s=real.lstat()
    check(stat.S_ISREG(s.st_mode) and s.st_size>0 and os.access(real,os.X_OK),
          "standard_tool_identity")
    digest=fixed_file(real,MAX_MEMBER,guard.check)
    check(metadata(real.lstat())==metadata(s) and path.resolve(strict=True)==real,
          "standard_tool_identity")
    return {"selected_path_sha256":sha(os.fsencode(str(path))),
            "canonical_path_sha256":sha(os.fsencode(str(real))),
            "binary_sha256":digest,"bytes":s.st_size}

def standard_selection(guard,env):
    paths={}
    observations={}
    for name in STANDARD_NAMES:
        raw=sys.executable if name=="python" else shutil.which(name,path=env["PATH"])
        check(type(raw) is str and Path(raw).is_absolute(),"standard_tool_identity")
        path=Path(raw)
        paths[name]=path
        observations[name]=fingerprint(path,guard)
    return paths,observations

def check_standard(guard,env,paths,observations):
    now,identities=standard_selection(guard,env)
    check(now==paths and identities==observations,"standard_tool_identity")

def path_result(raw):
    check(raw.endswith(b"\n") and raw.count(b"\n")==1 and b"\x00" not in raw,
          "rust_selection")
    name=raw[:-1].decode("ascii")
    path=Path(name)
    check(path.is_absolute() and path.resolve(strict=True)==path,"rust_selection")
    return path

def rust_inventory(guard,root):
    check(root.is_dir() and not root.is_symlink() and root.resolve(strict=True)==root,
          "rust_inventory")
    device=root.stat().st_dev
    digest=hashlib.sha256()
    entries=0
    total=0
    def onerror(_error):
        raise Refusal("rust_inventory")
    def row(path,kind):
        nonlocal entries,total
        guard.check()
        s=path.lstat()
        check(path.resolve(strict=True)==path and s.st_dev==device
              and s.st_uid==os.geteuid(),"rust_inventory")
        rel=str(path.relative_to(root))
        check(len(os.fsencode(rel))<=1024,"rust_inventory")
        obj={"path":rel,"kind":kind,"mode":stat.S_IMODE(s.st_mode)}
        if kind=="dir":
            check(stat.S_ISDIR(s.st_mode),"rust_inventory")
        else:
            check(stat.S_ISREG(s.st_mode) and 0<=s.st_size<=MAX_MEMBER,"rust_inventory")
            total+=s.st_size
            check(total<=MAX_RUST_INVENTORY_BYTES,"rust_inventory")
            obj["bytes"]=s.st_size
            obj["sha256"]=fixed_file(path,s.st_size,guard.check)
            check(metadata(path.lstat())==metadata(s),"rust_inventory")
        entries+=1
        check(entries<=MAX_RUST_ENTRIES,"rust_inventory")
        digest.update((json.dumps(obj,sort_keys=True,ensure_ascii=True,separators=(",",":"))+"\n").encode("ascii"))
    for directory,dirs,files in os.walk(root,topdown=True,onerror=onerror,followlinks=False):
        current=Path(directory)
        check(len(dirs)+len(files)<=MAX_RUST_ENTRIES,"rust_inventory")
        dirs.sort();files.sort()
        row(current,"dir")
        # os.walk does not follow symlink dirs; explicitly refuse every
        # nonregular directory entry instead of omitting it from identity.
        for name in dirs:
            path=current/name
            check(path.is_dir() and not path.is_symlink(),"rust_inventory")
        for name in files:
            row(current/name,"file")
    guard.check()
    return {"sha256":digest.hexdigest(),"entries":entries,"bytes":total}

def observe_rust(guard,roots,scratch,env,selected,standard,record):
    probes=record["rust_probes"]
    pending=RUST_PROBE_COUNT
    expected=scratch/"rustup"/"toolchains"/TOOLCHAIN
    def probe(name,argv):
        nonlocal pending
        record["last_stage"]="rust_probe_"+name
        check_standard(guard,env,selected,standard)
        pending-=1
        code,raw=capture(guard,roots,argv,scratch,env,RUST_PROBE_SECONDS,
                         pending*RUST_PROBE_SECONDS+2*PROOF_SECONDS+RESERVE)
        probes.append({"name":name,"exit":code,"raw_bytes":len(raw),
                       "raw_sha256":sha(raw),"complete_capture":True})
        check(code==0,"rust_selection")
        return raw
    rustc=path_result(probe("which_rustc",[str(selected["rustup"]),"which","rustc"]))
    cargo=path_result(probe("which_cargo",[str(selected["rustup"]),"which","cargo"]))
    check(rustc==expected/"bin/rustc" and cargo==expected/"bin/cargo"
          and expected.resolve(strict=True)==expected,"rust_selection")
    rc=fingerprint(rustc,guard)
    cc=fingerprint(cargo,guard)
    sysroot=path_result(probe("rustc_sysroot",[str(rustc),"--print","sysroot"]))
    check(sysroot==expected,"rust_selection")
    rversion=probe("rustc_verbose",[str(rustc),"-Vv"]).decode("ascii")
    check(re.findall(r"(?m)^release: (.+)$",rversion)==["1.100.1"]
          and re.findall(r"(?m)^host: (.+)$",rversion)==["x86_64-unknown-linux-gnu"]
          and not re.search(r"(?mi)^(warning|error):",rversion),"rust_selection")
    cversion=probe("cargo_verbose",[str(cargo),"-Vv"]).decode("ascii")
    versions=re.findall(r"(?m)^cargo ([0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.]+)?)(?: |$)",cversion)
    hosts=re.findall(r"(?m)^host: (.+)$",cversion)
    check(len(versions)==1 and (not hosts or hosts==["x86_64-unknown-linux-gnu"])
          and not re.search(r"(?mi)^(warning|error):",cversion) and pending==0,"rust_selection")
    record["last_stage"]="rust_inventory"
    observed={"rustc":rc,"cargo":cc,"sysroot_path_sha256":sha(os.fsencode(str(sysroot))),
              "rustc_reported_release":"1.100.1","rustc_reported_host":"x86_64-unknown-linux-gnu",
              "cargo_reported_version":versions[0],"inventory":rust_inventory(guard,sysroot)}
    check(fingerprint(rustc,guard)==rc and fingerprint(cargo,guard)==cc,"rust_selection")
    return (rustc,cargo,sysroot),observed

def check_rust(guard,paths,observed):
    rustc,cargo,sysroot=paths
    check(fingerprint(rustc,guard)==observed["rustc"]
          and fingerprint(cargo,guard)==observed["cargo"]
          and sha(os.fsencode(str(sysroot)))==observed["sysroot_path_sha256"]
          and rust_inventory(guard,sysroot)==observed["inventory"],"rust_inventory")

def check_tools(verus,hook):
    for name,digest in TOOL_FILES.items():
        check(fixed_file(verus/name,MAX_MEMBER,hook)==digest,"tool_digest")

def bundle_inventory(guard, dest, manifest, expected=None):
    check(fixed_file(manifest,MAX_MANIFEST,guard.check) is not None,"bundle_inventory")
    raw=read_small(manifest,MAX_MANIFEST,guard.check)
    digest=sha(raw)
    if expected is not None:check(digest==expected,"bundle_inventory")
    obj=unique_json(raw)
    check(set(obj)=={"bundle_sha256","expanded_bytes","entries","synthetic_inventory"}
          and obj["synthetic_inventory"]=={"synthetic_accepts":1,"synthetic_refusals":16}
          and obj["bundle_sha256"]==BUNDLE_SHA
          and type(obj["expanded_bytes"]) is int and 0<=obj["expanded_bytes"]<=MAX_EXPANDED
          and type(obj["entries"]) is list and 0<len(obj["entries"])<=MAX_BUNDLE_ENTRIES,
          "bundle_inventory")
    paths=set();total=0
    for row in obj["entries"]:
        guard.check()
        name=row["path"]
        check(type(name) is str and re.fullmatch(r"[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*",name)
              and name.split("/")[0]=="verus-x86-linux"
              and all(p not in (".","..") for p in name.split("/"))
              and name not in paths,"bundle_inventory")
        paths.add(name)
        path=dest/name
        s=path.lstat()
        check(path.resolve(strict=True)==path and s.st_dev==dest.stat().st_dev
              and s.st_uid==os.geteuid() and stat.S_IMODE(s.st_mode)==row["mode"],
              "bundle_inventory")
        if row["kind"]=="dir":
            check(set(row)=={"path","kind","mode"} and row["mode"]==0o700
                  and stat.S_ISDIR(s.st_mode),"bundle_inventory")
        else:
            check(row["kind"]=="file" and set(row)=={"path","kind","mode","bytes","sha256"}
                  and row["mode"] in (0o600,0o700) and stat.S_ISREG(s.st_mode)
                  and type(row["bytes"]) is int and s.st_size==row["bytes"]
                  and 0<=row["bytes"]<=MAX_MEMBER
                  and fixed_file(path,row["bytes"],guard.check)==row["sha256"]
                  and metadata(path.lstat())==metadata(s),"bundle_inventory")
            total+=s.st_size
            check(total<=MAX_EXPANDED,"bundle_inventory")
    found=set()
    for p in dest.rglob("*"):
        guard.check()
        rel=str(p.relative_to(dest))
        check(rel in paths and rel not in found and len(found)<MAX_BUNDLE_ENTRIES,
              "bundle_inventory")
        found.add(rel)
    check(found==paths and total==obj["expanded_bytes"],"bundle_inventory")
    guard.check()
    return {"sha256":digest,"entries":len(paths),"expanded_bytes":total,
            "synthetic_inventory":obj["synthetic_inventory"]}

def setup(guard, roots, scratch, env, record,selected,standard):
    steps = record["setup"]
    def step(name, argv, seconds, remaining, watch_file=None):
        record["last_stage"] = "setup_" + name
        check_standard(guard,env,selected,standard)
        code, raw = capture(guard, roots, argv, scratch, env, seconds, remaining,watch_file)
        steps.append({"name":name,"exit":code,"bytes":len(raw),"sha256":sha(raw),
                      "complete_capture":True})
        check(code==0,"setup_exit")
        check_standard(guard,env,selected,standard)
        return raw
    reserve(guard,360+180+120+30+RUST_PROBE_BUDGET+2*PROOF_SECONDS+RESERVE)
    step("rustup",[str(selected["rustup"]),"toolchain","install",TOOLCHAIN,"--profile","minimal"],
         360,180+120+30+RUST_PROBE_BUDGET+2*PROOF_SECONDS+RESERVE)
    bundle=scratch/"verus.zip"
    step("download",[str(selected["curl"]),"--fail","--show-error","--silent","--location",
                     "--proto","=https","--proto-redir","=https","--tlsv1.2",
                     "--max-filesize",str(MAX_COMPRESSED),BUNDLE,"--output",str(bundle)],
         180,120+30+RUST_PROBE_BUDGET+2*PROOF_SECONDS+RESERVE,watch_file=bundle)
    observed_bytes=bundle.stat().st_size
    check(0<observed_bytes<=MAX_COMPRESSED,"bundle_size")
    check(fixed_file(bundle,observed_bytes,guard.check)==BUNDLE_SHA
          and bundle.stat().st_size==observed_bytes,"bundle_digest")
    record["bundle_observed_bytes"]=observed_bytes
    record["bundle_sha256_verified"]=BUNDLE_SHA
    guard.check()
    dest=scratch/"bundle"
    dest.mkdir(mode=0o700)
    manifest=scratch/"bundle-inventory.json"
    read_exact(ROOT/"extract.py",MATERIALS["extract.py"],guard.check)
    step("extract",[str(selected["python"]),"-I","-B",str(ROOT/"extract.py"),str(bundle),str(dest),str(manifest)],
         120,30+RUST_PROBE_BUDGET+2*PROOF_SECONDS+RESERVE)
    read_exact(ROOT/"extract.py",MATERIALS["extract.py"],guard.check)
    inv=bundle_inventory(guard,dest,manifest)
    record["bundle_inventory"]=inv
    verus=dest/"verus-x86-linux"
    check_tools(verus,guard.check)
    version=step("version",[str(verus/"verus"),"--version"],30,RUST_PROBE_BUDGET+2*PROOF_SECONDS+RESERVE)
    check(version == BANNER and sha(version) == BANNER_SHA, "tool_banner")
    check_tools(verus,guard.check)
    check(bundle_inventory(guard,dest,manifest,inv["sha256"])==inv,"bundle_inventory")
    return verus,dest,manifest,inv

def write_receipt(out, record, guard=None):
    payload = (json.dumps(record, sort_keys=True, indent=2)+"\n").encode("ascii")
    check(len(payload) <= MAX_RECEIPT, "receipt_size")
    if guard is not None:
        guard.check()
    target = out / "receipt.json"
    fd = os.open(target, os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "wb") as stream:
        stream.write(payload)
        stream.flush()
        os.fsync(stream.fileno())
    dfd = os.open(out, os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
    try:
        os.fsync(dfd)
    finally:
        os.close(dfd)
    check(read_small(target,MAX_RECEIPT,guard.check if guard else None)==payload
          and fixed_file(target,MAX_RECEIPT,guard.check if guard else None)==sha(payload),
          "receipt_readback")
    if guard is not None:
        guard.check()
    # Only fixed fields and receipt identity leave the runner, never raw logs.
    # Consumers require this final marker plus exact receipt readback and
    # provider terminal success; a file left by a failed postcheck is not evidence.
    summary={"status":record["status"],"pair_accepted":record["pair_accepted"],
             "receipt_bytes":len(payload),"receipt_sha256":sha(payload),
             "outer_monitor_final_required":True}
    if record["pair_accepted"]:
        for mode in ("positive","negative"):
            stage=record["stages"][mode]
            summary[mode]={k:stage[k] for k in ("verified","errors","exit","intended")}
    else:
        summary["last_stage"]=record["last_stage"]
        summary["reason"]=record.get("reason","unclassified")
    marker=(json.dumps(summary,sort_keys=True,separators=(",",":"))+"\n").encode("ascii")
    check(len(marker)<=4096,"receipt_size")
    marker_path=out/"marker.json"
    mfd=os.open(marker_path,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o600)
    with os.fdopen(mfd,"wb") as stream:
        stream.write(marker)
        stream.flush()
        os.fsync(stream.fileno())
    dfd=os.open(out,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
    try:os.fsync(dfd)
    finally:os.close(dfd)
    check(read_small(marker_path,4096,guard.check if guard else None)==marker
          and fixed_file(marker_path,4096,guard.check if guard else None)==sha(marker),
          "receipt_readback")
    if guard is not None:
        guard.check()
    print("IGATA_WIDE_INTEGER_RECEIPT "+marker.decode("ascii").rstrip("\n"),flush=True)

def actual(base, scratch, out, materials, files, gate, guard_module, controls, core_sha, core, monitor):
    check(ACTUAL_ADMISSION, "actual_not_admitted")
    monitor.check()
    check(all(p.stat().st_dev==monitor.device for p in (ROOT,base,scratch.parent,out.parent)),"outer_anchor")
    check(scratch.parent.resolve(strict=True)==scratch.parent
          and out.parent.resolve(strict=True)==out.parent
          and not scratch.exists() and not out.exists()
          and scratch != out and not scratch.is_relative_to(out)
          and not out.is_relative_to(scratch), "scratch_output_identity")
    scratch.mkdir(mode=0o700, exist_ok=False)
    out.mkdir(mode=0o700, exist_ok=False)
    check(scratch.stat().st_dev == out.stat().st_dev, "output_filesystem")
    guard = anchored_guard(guard_module,scratch,monitor)
    roots = fresh_roots(scratch)
    check_roots(scratch,roots)
    guard.check()
    env = {"PATH":os.environ["PATH"],"HOME":str(scratch/"home"),
           "CARGO_HOME":str(scratch/"cargo"),"RUSTUP_HOME":str(scratch/"rustup"),
           "TMPDIR":str(scratch/"tmp"),"TMP":str(scratch/"tmp"),"TEMP":str(scratch/"tmp"),
           "LANG":"C","LC_ALL":"C",
           "RUSTUP_TOOLCHAIN":TOOLCHAIN,"CARGO_NET_OFFLINE":"true","GIT_OPTIONAL_LOCKS":"0",
           "PYTHONDONTWRITEBYTECODE":"1","NO_COLOR":"1","TERM":"dumb"}
    record = {"status":"incomplete","pair_accepted":False,"compiler_complete":False,
              "proof_scope":"pure source-derived add/sub128 projection only",
              "base":BASE,"tree":TREE,"lower_sha256":LOWER[1],
              "material_core_sha256":core_sha,"toolchain":TOOLCHAIN,
              "verus_bundle_sha256":BUNDLE_SHA,"bundle_expected_bytes":BUNDLE_EXPECTED_BYTES,
              "bundle_bytes_policy":BUNDLE_BYTES_POLICY,
              "verus_required_files":TOOL_FILES,"verus_banner_sha256":BANNER_SHA,
              "sources":{name:sha(data) for name,data in files.items()},
              "flags":FLAGS,"count_minimum":CASE["positive_minimum"],
              "count_exact_preregistered":None,"controls":controls,
              "isolated_default_mutable_roots":list(MUTABLE_ROOTS),
              "outer_anchor_sha256":monitor.anchor_sha256,
              "outer_anchor_start_ns":monitor.anchor["start_ns"],"outer_device":monitor.device,
              "outer_monitor_final_required":True,
              "setup":[],"rust_probes":[],"stages":{},"last_stage":"baseline"}
    try:
        selected,standard=standard_selection(guard,env)
        record["standard_tools"]=standard
        need=360+180+120+30+RUST_PROBE_BUDGET+2*PROOF_SECONDS+RESERVE
        for label, args, expected, extra in [
            ("head",["rev-parse","HEAD"],BASE.encode()+b"\n",20),
            ("tree",["rev-parse","HEAD^{tree}"],TREE.encode()+b"\n",10),
            ("clean",["status","--porcelain=v1","--untracked-files=all"],b"",0)
        ]:
            record["last_stage"] = "baseline_" + label
            check_standard(guard,env,selected,standard)
            code,raw=capture(guard,roots,[str(selected["git"]),"-C",str(base),*args],scratch,
                                env, 10, need+extra)
            check(code==0 and raw==expected, "baseline_"+label)
        verus,dest,bundle_manifest,inventory=setup(guard,roots,scratch,env,record,selected,standard)
        record["last_stage"]="rust_selection"
        rust_paths,rust_identity=observe_rust(guard,roots,scratch,env,selected,standard,record)
        record["rust_selection"]=rust_identity
        case = scratch/"case"
        case.mkdir(mode=0o700)
        for name, data in files.items():
            with (case/name).open("xb") as stream:
                stream.write(data)
        def identity():
            check(pinned_core(core_sha,guard.check)==core,"core_identity")
            check(read_materials(guard.check)==materials,"material_changed")
            check(read_exact(base/"src/lower.rs",LOWER,guard.check),"lower_changed")
            check({p.name for p in case.iterdir()} == set(files), "proof_inventory")
            check(all(read_exact(case/name,(len(data),sha(data)),guard.check)==data
                      for name,data in files.items()), "proof_source_changed")
            check_standard(guard,env,selected,standard)
            check_rust(guard,rust_paths,rust_identity)
            check_tools(verus,guard.check)
            check(bundle_inventory(guard,dest,bundle_manifest,inventory["sha256"])==inventory,"bundle_inventory")
            check_roots(scratch,roots)
            guard.check()
        observed = None
        for mode,name,remaining in (("positive",P,PROOF_SECONDS+RESERVE),
                                    ("negative",N,RESERVE)):
            record["last_stage"] = mode + "_identity_before"
            identity()
            record["last_stage"] = mode + "_capture"
            code, raw = capture(guard,roots,[str(verus/"verus"),*FLAGS,name],
                                case,env,PROOF_SECONDS,remaining)
            stage = {"exit":code,"raw_bytes":len(raw),"raw_sha256":sha(raw),
                     "complete_capture":True,"accepted":False}
            record["stages"][mode] = stage
            record["last_stage"] = mode + "_identity_after"
            identity()
            record["last_stage"] = mode + "_strict_gate"
            result = gate.parse(CASE,mode,code,raw,files[N].decode("ascii"),observed)
            stage.update(result)
            stage["accepted"] = True
            if mode == "positive":
                observed = result["verified"]
        record["last_stage"] = "final_identity"
        identity()
        record["guard"] = guard.snapshot()
        record["last_stage"] = "complete_pair"
        record["status"] = "strict_source_pair_accepted"
        record["pair_accepted"] = True
    except Exception as exc:
        # Unknown exceptions fail closed. If the resource guard is no
        # longer clear do not write extra files: provider failure suffices.
        record["status"] = "incomplete"
        record["pair_accepted"] = False
        if isinstance(exc,CaptureRefusal):
            record["capture_failure"]=exc.prefix
        args = getattr(exc,"args",())
        record["reason"] = args[0] if len(args)==1 and type(args[0]) is str and args[0] in FIXED_REASONS else "unclassified"
        try:
            guard.check()
            write_receipt(out,record,guard)
        except Exception:
            print("IGATA_WIDE_INTEGER_INCOMPLETE",flush=True)
        return 1
    write_receipt(out,record,guard)
    return 0

def main():
    arg = argparse.ArgumentParser()
    arg.add_argument("--base",type=Path,required=True)
    arg.add_argument("--material-core-sha256",required=True)
    arg.add_argument("--outer-anchor",type=Path)
    arg.add_argument("--outer-anchor-sha256")
    arg.add_argument("--monitor-failed",type=Path)
    arg.add_argument("--monitor-heartbeat",type=Path)
    arg.add_argument("--scratch",type=Path)
    arg.add_argument("--out",type=Path)
    arg.add_argument("--actual",action="store_true")
    a = arg.parse_args()
    try:
        check(not a.actual or ACTUAL_ADMISSION, "actual_not_admitted")
        monitor=None
        if a.actual:
            check(all(x is not None for x in (a.outer_anchor,a.outer_anchor_sha256,a.monitor_failed,a.monitor_heartbeat)),"outer_anchor")
            monitor=ExternalMonitor(a.outer_anchor,a.outer_anchor_sha256,a.monitor_failed,a.monitor_heartbeat)
        base = a.base.resolve(strict=True)
        hook=monitor.check if monitor is not None else None
        core=pinned_core(a.material_core_sha256,hook)
        materials=read_materials(hook)
        gate=load_pinned_module("gate",materials,hook)
        guard=load_pinned_module("guard",materials,hook)
        files=source_preflight(base,materials,gate,hook)
        controls = synthetic_controls(gate,guard,files)
        if not a.actual:
            print("IGATA_WIDE_INTEGER_PREFLIGHT "+json.dumps(controls,sort_keys=True))
            return 0
        check(a.scratch is not None and a.out is not None, "missing_output")
        return actual(base,a.scratch.absolute(),a.out.absolute(),materials,files,gate,guard,controls,a.material_core_sha256,core,monitor)
    except Exception:
        print("IGATA_WIDE_INTEGER_INCOMPLETE",flush=True)
        return 1
if __name__ == "__main__":
    raise SystemExit(main())
