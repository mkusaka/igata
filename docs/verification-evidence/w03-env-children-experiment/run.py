"""Fresh current-compiler, test-only experiment. The baseline runtime is unchanged."""
from __future__ import annotations
import argparse, base64, hashlib, importlib.util, json, os, re, signal, subprocess, sys, time
from pathlib import Path

BASE = "3b629a51d28477dbfa3c4271938eed2bd402962073dbb15bdff1e180e750c6ff"
BASE_TREE = "ee53daaaab2d646d2a2c15270105c934fee05b2f6e16c748793f7ed492b5b9ef"
CANDIDATE_TREE = "d371190b805b748c2e6d82ef95b78b8c07dd8bc673b50de968330dd068c19e12"
TEST_SOURCE = "bd234bef3b385351e590ecac7ff14cc526cc664b626d8d76b3c681520daa2d4a"
PATCH = "0f19cc358f738bcddca2bb6c68202fb68d54c29a904a728d0389ad437a491eb4"
WAT = "f9f4b3b2f8b907be157cdce6dad90c9bb83621ba1b7ac789b070a45cec9e61da"
DRIVER = "11779802976bd1140526036e421abd0a9d5e468aacad417b167637b86e637333"
GUARD = "0a4a123f9e813aa366fb12dc6bbbafce25f4cb38236354dc159e37b3f7776d81"
TESTS = ["inherited_preview2_arguments_are_captured_in_separate_child_memories",
         "nested_components_share_bindings_and_isolate_state"]

def helper():
    here = Path(__file__).resolve().parent.parent/"w03-seed-experiment/run.py"
    if hashlib.sha256(here.read_bytes()).hexdigest() != GUARD:
        raise RuntimeError("guard pin mismatch")
    spec=importlib.util.spec_from_file_location("w03_guard",here)
    mod=importlib.util.module_from_spec(spec); spec.loader.exec_module(mod)
    return mod

def alias_mutant(source):
    old=b'(export "right" (instance $right))'
    new=b'(export "right" (instance $left))'
    if source.count(old)!=1 or source.count(new)!=0:
        raise RuntimeError("ambiguous original child export")
    return source.replace(old,new,1)

def expected_panic(rc, output):
    # This is the saved-list assertion, not an arbitrary failure/compilation error.
    checks=(rc==101,"panicked at src/main.rs:24:" in output,
            "assertion `left == right` failed" in output,
            'left: Ok(Some(List([String("before"), String("λ🍉"), String(""), String("a\\0b")])))' in output,
            'right: Ok(Some(List([])))' in output)
    if not all(checks):
        raise RuntimeError("alias mutation did not fail the exact saved-list assertion")

def negative(binary, expected_sha):
    def sha(v):return hashlib.sha256(v).hexdigest()
    if not binary.is_file() or sha(binary.read_bytes())!=expected_sha:
        raise RuntimeError("mutant binary identity mismatch")
    p=subprocess.run([str(binary)],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=15,
                     env={**os.environ,"RUST_BACKTRACE":"0"},stdin=subprocess.DEVNULL)
    output=p.stdout.decode(errors="replace")
    try:
        expected_panic(p.returncode,output)
    except RuntimeError:
        print(json.dumps({"observed_exit":p.returncode,"raw_sha256":sha(p.stdout),"raw_bytes":len(p.stdout),"saved_list_site_observed":"src/main.rs:24:" in output,"assertion_observed":"assertion `left == right` failed" in output},sort_keys=True),file=sys.stderr)
        raise
    print(json.dumps({"exit":p.returncode,"exact_saved_list_assertion":True,"raw_sha256":sha(p.stdout),"bytes":len(p.stdout)},sort_keys=True))

def main():
    p=argparse.ArgumentParser()
    for k in ("source","materials","scratch","out"):
        p.add_argument("--"+k,type=Path,required=True)
    a=p.parse_args();src,mat,scratch,out=(getattr(a,k).resolve() for k in ("source","materials","scratch","out"))
    g=helper()
    class Short(g.Monitor):
        def check(self):
            super().check()
            g.need(time.monotonic()-self.start<13*60,"13 minute command deadline")
    scratch.mkdir(exist_ok=False);out.mkdir(exist_ok=False)
    m=Short(scratch,out,[src,mat,scratch,out,os.environ.get("RUNNER_TEMP"),os.environ.get("GITHUB_WORKSPACE"),os.environ.get("HOME")])
    r={"status":"not_verified","adopted":False,"baseline":BASE,"baseline_tree":BASE_TREE,
       "candidate_tree":CANDIDATE_TREE,"patch_sha256":PATCH,"exact_tests":[],"cases":{}}
    error=None
    try:
        pins=json.loads((mat/"materials-sha256.json").read_text())
        g.need(pins=={k:v for k,v in g.manifest(mat).items() if k!="materials-sha256.json"},"material inventory")
        g.need(g.git(src,"rev-parse","HEAD")==BASE and g.git(src,"rev-parse","HEAD^{tree}")==BASE_TREE and not g.git(src,"status","--porcelain"),"clean source pin")
        expected={"tests/component.rs":TEST_SOURCE,"tests/guests/preview2-env-children.wat":WAT,"tests/fixtures/preview2-env-children.in":DRIVER}
        patch=scratch/"candidate.patch";patch.write_bytes(base64.b64decode((mat/"candidate.patch.b64").read_bytes().replace(b"\n",b""),validate=True))
        g.need(g.sha(patch)==PATCH and g.sha(src/"Cargo.lock")==g.LOCK,"patch/lock identity")
        tmp=scratch/"tmp";tmp.mkdir()
        env={k:os.environ[k] for k in ("PATH","HOME","LANG","SSL_CERT_FILE","SSL_CERT_DIR") if k in os.environ}
        env.update(RUSTUP_HOME=str(scratch/"rustup"),CARGO_HOME=str(scratch/"cargo"),TMPDIR=str(tmp),
                   RUSTUP_TOOLCHAIN="1.101.0",RUSTFLAGS="-C debuginfo=0",CARGO_INCREMENTAL="0",CARGO_BUILD_JOBS="2",
                   CARGO_PROFILE_DEV_DEBUG="0",CARGO_PROFILE_TEST_DEBUG="0",CARGO_PROFILE_RELEASE_PANIC="unwind",
                   CARGO_PROFILE_RELEASE_DEBUG="0",PYTHONDONTWRITEBYTECODE="1",LC_ALL="C",TZ="UTC")
        m.run("patch-check",["git","apply","--check","--index",patch],env,src,20)
        m.run("patch-apply",["git","apply","--index","--whitespace=error-all",patch],env,src,20)
        g.need(g.git(src,"write-tree")==CANDIDATE_TREE and set(g.git(src,"diff","--cached","--name-only").splitlines())==set(expected) and all(g.sha(src/f)==h for f,h in expected.items()),"candidate changed unapproved content")
        m.run("toolchain",["rustup","toolchain","install","1.101.0","--profile","minimal","--no-self-update"],env,src,130)
        rust=m.run("rustc",["rustc","-Vv"],env,src,15)
        cargo=m.run("cargo",["cargo","-V"],env,src,15).strip()
        g.need("commit-hash: "+g.RUST+"\n" in rust and "release: 1.101.0\n" in rust and "host: "+g.HOST+"\n" in rust and cargo=="cargo 1.101.0 (6b5fa4792 2026-12-16)","toolchain pin")
        m.run("fetch-locked",["cargo","fetch","--locked","--target",g.HOST],env,src,120)
        env["CARGO_NET_OFFLINE"]="true";target=scratch/"compiler-target";g.need(not target.exists(),"target not empty")
        options=["--locked","--offline","--target-dir",target,"--features","wit"]
        build=m.run("build-fresh-compiler",["cargo","build",*options,"--bin","igata"],env,src,300)
        compiler=target/"debug/igata";csha=g.fresh_build(build,compiler);r["fresh_compiler_sha256"]=csha
        for name in TESTS:
            g.check_compiler(compiler,csha)
            log=m.run("test-"+name,["cargo","test",*options,"--test","component",name,"--","--exact","--test-threads=1"],env,src,160)
            r["exact_tests"].append(g.exact_test(name,log))
            g.check_compiler(compiler,csha)
        original=src/"tests/guests/preview2-env-children.wat";driver=src/"tests/fixtures/preview2-env-children.in"
        mutant=scratch/"child-alias-mutant.wat";mutant.write_bytes(alias_mutant(original.read_bytes()))
        for name,wat in [("original",original),("mutant",mutant)]:
            g.check_compiler(compiler,csha); guest=scratch/(name+"-guest"); tgt=scratch/(name+"-target")
            m.run("generate-"+name,[compiler,"compile",wat,"-o",guest,"--jobs","1","--split-crates","0"],env,src,60)
            files=g.manifest(guest);lib=(guest/"src/lib.rs").read_bytes()
            g.need("Cargo.lock" not in files and "src/main.rs" not in files and {"Cargo.toml","src/lib.rs","src/part0.rs"}<=files.keys(),"unexpected emitted crate")
            used={}
            for rel in ["src/component/preview.in","src/component/runtime.in","src/component/bridge.in"]:
                data=(src/rel).read_bytes();g.need(lib.count(data)==1,"genuine emitted template mismatch");used[rel]=g.digest(data)
            (guest/"src/main.rs").write_bytes(driver.read_bytes());g.actual_guest(files,g.manifest(guest),DRIVER)
            m.run("lock-"+name,["cargo","generate-lockfile","--offline"],env,guest,30);lock=g.sha(guest/"Cargo.lock")
            metadata=m.run("graph-"+name,["cargo","metadata","--locked","--offline","--format-version","1"],env,guest,30)
            graph=g.package_names(metadata,guest)
            m.run("build-"+name,["cargo","build","--release","--locked","--offline","--target-dir",tgt],env,guest,120)
            binary=tgt/"release/igata-guest";bsha=g.sha(binary)
            case={"wat_sha256":g.sha(wat),"inputs_sha256":files,"runtime_templates":used,"driver_sha256":DRIVER,"lock_sha256":lock,"ordinary_graph":graph,"binary_sha256":bsha}
            if name=="original":
                m.run("actual-original",[binary],env,guest,30)
                case.update(assertions=26,versioned_host_calls=4,child_memories=2)
            else:
                check=m.run("actual-mutant-expect-assertion",[sys.executable,"-B",Path(__file__).resolve(),"--negative",binary,bsha],env,guest,35)
                neg=json.loads(check);g.need(neg.get("exit")==101 and neg.get("exact_saved_list_assertion") is True,"wrong negative receipt")
                case["negative"]=neg
            final=dict(files);final.update({"Cargo.lock":lock,"src/main.rs":DRIVER})
            g.need(final==g.manifest(guest) and g.sha(binary)==bsha,"generated source/binary changed during execution")
            r["cases"][name]=case;g.check_compiler(compiler,csha)
        g.need(g.git(src,"write-tree")==CANDIDATE_TREE and not g.git(src,"diff","--name-only") and g.sha(src/"Cargo.lock")==g.LOCK,"source drift")
        m.check();r["status"]="fresh_two_child_isolation_passed"
    except Exception as e:
        error=str(e) if isinstance(e,RuntimeError) else type(e).__name__;r["failure"]=error
    finally:
        r.update(steps=m.steps,peak_scratch_physical_bytes=m.peak,minimum_available_disk_bytes=m.low_free,minimum_available_ram_bytes=m.low_ram)
        g.write(out/"receipt.json",r)
    compact={k:r[k] for k in ("status","fresh_compiler_sha256","exact_tests","failure") if k in r}
    if "original" in r["cases"]:compact["original"]={k:r["cases"]["original"][k] for k in ("assertions","versioned_host_calls","child_memories","binary_sha256","ordinary_graph","runtime_templates")}
    if "mutant" in r["cases"]:compact["mutant"]=r["cases"]["mutant"]["negative"]
    rendered=json.dumps(compact,sort_keys=True);g.need(len(rendered.encode())<=4096,"summary too large")
    print("W03_CHILD_FINAL "+rendered,flush=True)
    return 1 if error else 0

if __name__=="__main__":
    if len(sys.argv)==4 and sys.argv[1]=="--negative":
        negative(Path(sys.argv[2]),sys.argv[3])
    else:
        raise SystemExit(main())
