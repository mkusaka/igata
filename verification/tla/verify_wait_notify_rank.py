#!/usr/bin/env python3
"""Replay the conditional waiter rank proof offline. Historical bytes are gates, never a replacement for this run."""
from __future__ import annotations
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import signal
import subprocess
import time

HERE = Path(__file__).resolve().parent
EVIDENCE = "1431d9ebe68f0a97db964d2aa428a2d6209bb92828ca16f7979b59aaeec34703"
PIN = "ff97d67bd2dd1e3f277dbf182d4c907aa7b0eee8"
NAMES = ("Cargo.toml", "LICENSE", "README.md", "src/action.rs", "src/defs.rs",
         "src/lib.rs", "src/rules.rs", "src/state_machine.rs")
KINDS = ("positive", "negative")
FLAGS = ("--crate-type", "lib", "--num-threads", "1", "--no-cheating", "--multiple-errors", "10")
SPANS = ((7, "incorrect_foreign_address_gives_service"), (14, "incorrect_zero_low_word_advances_rank"),
         (21, "incorrect_poll_fairness_alone_reaches_ready_or_return"),
         (24, "incorrect_equal_to_ahead_selects_waiter"), (27, "incorrect_notified_cancelled_poll_returns_woken"))
MAXRAW = 65536

class Refused(Exception):
    pass

def need(condition, code):
    if not condition:
        raise Refused(code)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def checked(path, digest):
    need(path.is_file() and not path.is_symlink(), "input_type")
    with path.open("rb") as f:
        need(hashlib.file_digest(f, "sha256").hexdigest() == digest, "input_digest")

def document(path, digest):
    checked(path, digest)
    data = path.read_bytes()
    need(sha(data) == digest, "input_race")
    return json.loads(data)

def historical():
    e = document(HERE/"wait_notify_rank_evidence.json", EVIDENCE)
    need(e["status"] == "verified_conditional_queued_waiter_liveness", "receipt_status")
    return e

def verify_inputs(e, upstream, verus):
    trust = e["trust_inputs"]
    ledger = document(HERE/"upstream_initial_evidence.json", trust["upstream_manifest_sha256"])
    need(ledger["upstream_commit"] == PIN and set(ledger["sources"]) == set(NAMES), "upstream_set")
    need(upstream.is_dir() and not upstream.is_symlink() and not (upstream/"src").is_symlink(), "upstream_dir")
    for name in NAMES:
        path = upstream/name
        expected = ledger["sources"][name]
        checked(path, expected["sha256"])
        blob = path.read_bytes()
        need(len(blob) == expected["bytes"] and sha(blob) == expected["sha256"] and
             hashlib.sha1(b"blob " + str(len(blob)).encode() + b"\0" + blob).hexdigest() == expected["git_blob"],
             "upstream_blob")
    for name, digest in trust["installed_tool_files_sha256"].items():
        checked(verus.parent/name, digest)
    need(verus.name == "verus", "verus_name")
    checked(HERE/"wait_protocol_initial_evidence.json", trust["wait_model_prior_receipt_sha256"])
    checked(HERE/"wait_protocol.rs", trust["wait_model_sha256"])
    for name in ("wait_notify_rank.rs", "wait_notify_rank_negative.rs"):
        checked(HERE/name, e["inputs"][name])
    return trust

def blocks(raw):
    need(isinstance(raw, bytes) and len(raw) <= MAXRAW, "raw_size")
    try:
        s = raw.decode("utf8", errors="strict")
    except UnicodeError:
        raise Refused("raw_encoding") from None
    # Any non-blank bytes before or between known blocks must match a complete allowed block below.
    return [b.strip("\n") for b in re.split(r"(?m)(?=^(?:note:|error:|warning:|verification results::))", s) if b.strip("\n")]

def token(block):
    if re.match(r"^note: function body check (?:has been running for|finished in) \d+ seconds?\n", block):
        need(" --> pinned/rules.rs:2174:1\n" in block, "timing_location")
        return re.sub(r"^(note: function body check (?:has been running for|finished in)) \d+ seconds?",
                      r"\1 @SECONDS@", block, count=1)
    return block

def classify(e, kind, code, raw):
    need(kind in KINDS and type(code) is int and code == (0 if kind == "positive" else 1), "case_exit")
    ref = e["runs"]["positive2" if kind == "positive" else "negative1"]
    reference = ref["raw_output"].encode()
    need(sha(reference) == ref["raw_sha256"], "reference_sha")
    expected_blocks=blocks(reference); observed_blocks=blocks(raw)
    sums=[re.fullmatch(r"verification results:: (\d+) verified, (\d+) errors",b) for b in observed_blocks]
    sums=[(int(m[1]),int(m[2])) for m in sums if m]
    need(sums==[(169,0 if kind=="positive" else len(SPANS))],"observed_summary")
    verified,failures=sums[0]
    tail=1 if kind=="positive" else 2
    need(observed_blocks[-tail:]==expected_blocks[-tail:],"case_footer")
    expect = Counter(map(token, expected_blocks))
    seen = Counter(map(token, observed_blocks))
    # A fast job may omit both timing observer notes. Never omit or shorten a diagnostic.
    timing = [k for k in expect if k.startswith("note: function body check ")]
    need(len(timing) == 2 and all(expect[k] == 1 for k in timing), "reference_timing")
    if not any(seen.get(k,0) for k in timing):
        for k in timing:
            del expect[k]
    need(expect == seen, "diagnostic_inventory")
    errors = [k for k in seen if k.startswith("error: postcondition not satisfied\n")]
    need(len(errors) == (0 if kind == "positive" else len(SPANS)), "error_count")
    if kind == "negative":
        ls = (HERE/"wait_notify_rank_negative.rs").read_text().splitlines()
        got = []
        for er in errors:
            m = re.search(r"(?m)^\s*--> wait_notify_rank_negative\.rs:(\d+):13$", er)
            need(m and "failed this postcondition" in er, "error_location")
            line = int(m[1])
            need(1 < line <= len(ls) and ls[line-1].lstrip().startswith("ensures "), "source_position")
            fn = re.fullmatch(r"proof fn (incorrect_\w+)\(\)",ls[line-2].strip())
            need(fn, "source_function")
            got.append((line,fn[1]))
        need(tuple(sorted(got)) == SPANS, "source_spans")
    return {"exit":code, "verified":verified, "errors":failures, "raw_sha256":sha(raw),
            "raw_bytes":len(raw), "intended":list(SPANS) if errors else []}

def resource(out):
    stat=os.statvfs(out)
    ram=re.search(r"^MemAvailable:\s*(\d+) kB$",Path("/proc/meminfo").read_text(),re.M)
    need(ram is not None and int(ram[1])*1024 >= 4*2**30 and stat.f_bavail*stat.f_frsize >= 4*2**30,
         "resource_floor")

def bounded(args, out, timeout):
    resource(out)
    with subprocess.Popen(args, cwd=out, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, start_new_session=True) as p:
        raw=bytearray()
        end=time.monotonic()+timeout
        try:
            with selectors.DefaultSelector() as sel:
                sel.register(p.stdout,selectors.EVENT_READ)
                while sel.get_map():
                    need(time.monotonic()<end,"timeout")
                    resource(out)
                    for key,_ in sel.select(.2):
                        part=os.read(key.fileobj.fileno(),8192)
                        if not part:
                            sel.unregister(key.fileobj)
                        else:
                            raw.extend(part)
                            need(len(raw)<=MAXRAW,"output_guard")
            try:
                code=p.wait(timeout=max(.01,end-time.monotonic()))
            except subprocess.TimeoutExpired:
                raise Refused("timeout") from None
        finally:
            if p.poll() is None:
                try: os.killpg(p.pid,signal.SIGKILL)
                except ProcessLookupError: pass
                p.wait()
    return code,bytes(raw)

def replay(e, upstream, verus, out, timeout):
    need(1 <= timeout <= 120,"timeout_argument")
    verify_inputs(e,upstream,verus)
    resource(out.parent)
    out.mkdir(mode=0o700,exist_ok=False)
    stages={}
    result={"status":"failed","historical_receipt_sha256":EVIDENCE,"upstream_commit":PIN,"stages":stages}
    artifact=out/"rank-evidence.json"
    try:
        (out/"pinned").symlink_to(upstream/"src",target_is_directory=True)
        for n in ("wait_protocol.rs","wait_notify_rank.rs","wait_notify_rank_negative.rs"):
            (out/n).symlink_to(HERE/n)
        for kind in KINDS:
            name="rank_"+kind+".rs"
            source=e["replay"]["wrappers"][name].encode()
            need(sha(source)==e["inputs"][name],"wrapper")
            (out/name).write_bytes(source)
            verify_inputs(e,upstream,verus)
            code,raw=bounded([str(verus),*FLAGS,name],out,timeout)
            stages[kind]={"exit":code,"raw_sha256":sha(raw),"raw_bytes":len(raw),"accepted":False}
            check=classify(e,kind,code,raw)
            verify_inputs(e,upstream,verus)
            checked(out/name,e["inputs"][name])
            # Only full allowlisted diagnostics may become a stored/public log.
            (out/(kind+".log")).write_bytes(raw)
            stages[kind]={**check,"accepted":True}
        result["status"]="verified_conditional_queued_waiter_liveness_fresh"
    except Refused as err:
        result["failure_code"]=str(err)
        raise
    finally:
        artifact.write_text(json.dumps(result,sort_keys=True,indent=2)+"\n")
    return result

def self_test(e):
    name="wait_notify_rank_negative.rs"
    checked(HERE/name,e["inputs"][name])
    p=e["runs"]["positive2"]["raw_output"].encode()
    n=e["runs"]["negative1"]["raw_output"].encode()
    ok=lambda kind,code,raw:classify(e,kind,code,raw)
    ok("positive",0,p);ok("negative",1,n)
    pi=blocks(p)
    ok("positive",0,("\n\n".join(b for b in pi if not b.startswith("note: function body check "))).encode()+b"\n")
    cases=[
       ("old_failed","positive",1,e["runs"]["positive1"]["raw_output"].encode()),("bad_positive_exit","positive",1,p),
       ("bad_negative_exit","negative",0,n),("empty","positive",0,b""),("wrong_total","positive",0,p.replace(b"169 verified",b"168 verified")),
       ("unknown_prefix","positive",0,b"stray\n"+p),("unknown_suffix","positive",0,p+b"note: unknown\n"),
       ("warning","positive",0,b"warning: unregistered\n"+p),
       ("foreign_trigger","positive",0,p.replace(b"wait_protocol.rs:366:24",b"wait_notify_rank.rs:366:24")),
       ("shift_trigger","positive",0,p.replace(b"wait_protocol.rs:367:9",b"wait_protocol.rs:366:9")),
       ("new_timing","positive",0,p.replace(b"pinned/rules.rs:2174:1",b"pinned/rules.rs:2252:1")),
       ("half_timing","positive",0,("\n\n".join(b for b in pi if not b.startswith("note: function body check finished"))).encode()),
       ("wrong_summary","negative",1,n.replace(b"5 errors",b"4 errors")),
       ("other_failure","negative",1,n.replace(b"error: postcondition not satisfied",b"error: assertion failed",1)),
       ("wrong_column","negative",1,n.replace(b":7:13",b":7:12")),
       ("wrong_negative_body","negative",1,n.replace(b"ensures useful(example_registered(),example_registered()),",b"ensures false,")),
       ("wrong_source","negative",1,n.replace(b"wait_notify_rank_negative.rs",b"wait_protocol.rs")),
       ("replaced_span","negative",1,n.replace(b":21:13",b":24:13")),
       ("resource_limit","positive",0,p.replace(b"verification results::",b"note: resource limit exceeded\nverification results::")),
       ("oversize","negative",1,b"x"*(MAXRAW+1)),
       ("binary","positive",0,b"\xff"+p),("wrong_kind","typo",0,p)]
    bl=blocks(n);first=next(b for b in bl if b.startswith("error: postcondition"))
    cases += [("missing_first","negative",1,("\n\n".join(b for b in bl if b!=first)+"\n").encode()),
              ("duplicate_first","negative",1,(first+"\n\n").encode()+n),
              ("footer_reordered","negative",1,("\n\n".join(bl[-2:]+bl[:-2])+"\n").encode())]
    for label,kind,code,raw in cases:
        try: ok(kind,code,raw)
        except Refused: continue
        raise Refused("self_test_"+label)
    print(json.dumps({"recorded_actual_replays":2,"timing_pair_optional":1,"rejected_controls":len(cases)},sort_keys=True))

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test",action="store_true")
    parser.add_argument("--upstream-source",type=Path)
    parser.add_argument("--verus",type=Path)
    parser.add_argument("--out",type=Path)
    parser.add_argument("--timeout",type=int,default=90)
    a=parser.parse_args()
    try:
        e=historical()
        if a.self_test:
            need(not any((a.upstream_source,a.verus,a.out)),"mixed_mode")
            self_test(e)
        else:
            need(all((a.upstream_source,a.verus,a.out)),"upstream_source_verus_and_out_required")
            # No fallback downloader, binary search, Cargo invocation, or silent skip.
            need(not a.verus.is_symlink() and not a.upstream_source.is_symlink(),"input_symlink")
            result=replay(e,a.upstream_source.resolve(strict=True),a.verus.resolve(strict=True),a.out.absolute(),a.timeout)
            print(json.dumps({"status":result["status"],"input":EVIDENCE,"outcomes":
                {k:[v["exit"],v["verified"],v["errors"]] for k,v in result["stages"].items()}},sort_keys=True))
        return 0
    except Refused as exc:
        print("rank gate refused:",str(exc));return 1
    except (OSError,UnicodeError,ValueError,KeyError,TypeError) as exc:
        print("rank gate invalid:",type(exc).__name__);return 1
if __name__=="__main__":
    raise SystemExit(main())
