"""One isolated, fresh-compiler check for the Preview 2 seed interface. No adoption."""
from __future__ import annotations
import argparse, base64, collections, hashlib, json, os, re, shutil, signal, subprocess, time
from pathlib import Path

BASE = "1448b09bd05529e532e3642e3890ebc2c6b449f83a0d8d07f68d634f6535afd5"
BASE_TREE = "39b729e436441bdc34406083246b3a356bc257d936807d7c18f878b6a3ff5d77"
TREE = "50c105f368cf57cb98efa61a82a9225403449582144a4744e3d810831f0f7847"
PATCH = "96e93123197c3eee7a63dca610366307105eeed22b3c498f9404dcdb13e49581"
LOCK = "43b2860804ca3b0273ff1d2bce1214744e194b2d0cb4e7a5d15dd6795c979737"
RUST = "4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25"
HOST = "x86_64-unknown-linux-gnu"
EXPECTED = {
    "src/component/preview.in": "16b704d14b6e0687c6789a992226fa33ac7cf8e4c6a60f673e012eb7dd747c3f",
    "docs/components.md": "6d33dd4109d029ac4df545b7074f9881d785644464b66148107ded86b0102b71",
    "tests/component.rs": "cc0a1d165e9d27ac5748977f291d4345705b489d1f3ca2461116f56db12ee0c0",
    "tests/guests/preview2-seed.wat": "9c186bb01c08417da1fdcaeb6535f962c1e97c74fabeabafa66a63f33fe09284",
    "tests/fixtures/preview2-seed.in": "a76e76f6ca31d1f9609441ad4ead7c59068096bbbbcfb886f9454f366159389f",
}
TESTS = [
    "preview2_explicit_insecure_seed_is_independent_of_random",
    "linked_instances_and_canonical_values",
    "component_cli_lifts_string",
    "preview_poll_waits_for_timers_without_blocking_cooperative_callers",
]
GIB = 1 << 30

def need(value, label):
    if not value:
        raise RuntimeError(label)

def digest(data):
    return hashlib.sha256(data).hexdigest()

def sha(path):
    return digest(path.read_bytes())

def write(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")

def manifest(root):
    return {str(p.relative_to(root)): sha(p) for p in sorted(root.rglob("*")) if p.is_file()}

def physical_used(path):
    seen, size = set(), 0
    for parent, dirs, files in os.walk(path):
        for child in [".", *files]:
            try:
                st = (Path(parent) / child).lstat()
            except FileNotFoundError:
                continue
            key = (st.st_dev, st.st_ino)
            if key not in seen:
                seen.add(key)
                size += st.st_blocks * 512
    return size

def exact_test(name, output):
    lines = re.findall(r"(?m)^test (\S+) \.\.\. (ok|FAILED|ignored)\s*$", output)
    summaries = re.findall(r"(?m)^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out;", output)
    need(lines == [(name, "ok")] and len(summaries) == 1 and summaries[0][:4] == ("1", "0", "0", "0"), "missing, duplicate, ignored or failed exact test: " + name)
    return {"name": name, "passed": 1, "filtered": int(summaries[0][4])}

def actual_guest(before, after, driver):
    need("src/main.rs" not in before and before == {k:v for k,v in after.items() if k != "src/main.rs"} and after.get("src/main.rs") == driver, "emitted library bytes changed or the delivery driver was substituted")

def package_names(report, crate):
    obj = json.loads(report)
    packages = obj["packages"]
    need(len(packages) == 1 and packages[0]["name"] == "igata-guest" and packages[0]["source"] is None and Path(packages[0]["manifest_path"]).resolve() == crate/"Cargo.toml" and packages[0]["dependencies"] == [], "ordinary guest must be a single local crate with no dependencies")
    return ["igata-guest"]

def fresh_build(log, compiler):
    need(bool(re.search(r"(?m)^\s*Compiling igata v\S+",log)) and compiler.is_file() and os.access(compiler,os.X_OK), "fresh compiler build not observed")
    return sha(compiler)

def check_compiler(path, expected):
    need(path.is_file() and sha(path)==expected, "fresh compiler binary drift")

def report_summary(r):
    result={"status":r["status"],"candidate_adopted":False,"exact_tests":r["exact_tests"]}
    for field in ("fresh_compiler_sha256","configurations","assertions","ordinary_guest_graph","wasip2_oracles","failure"):
        if field in r: result[field]=r[field]
    line=json.dumps(result,sort_keys=True)
    need(len(line.encode()) <= 4096, "allowlisted summary too large")
    return line

class Monitor:
    def __init__(self, scratch, out, roots):
        self.scratch, self.out, self.roots = scratch, out, sorted(set(str(x) for x in roots if x), key=len, reverse=True)
        self.volumes = {Path(x) for x in [scratch, out, *roots] if x and Path(x).is_dir()}
        self.steps = []
        self.peak = 0
        self.low_free = self.low_ram = None
        self.start = time.monotonic()

    def check(self):
        size = physical_used(self.scratch)
        free = min(shutil.disk_usage(x).free for x in self.volumes)
        ram = int(next(x.split()[1] for x in Path("/proc/meminfo").read_text().splitlines() if x.startswith("MemAvailable:"))) * 1024
        self.peak = max(self.peak, size)
        self.low_free = free if self.low_free is None else min(self.low_free, free)
        self.low_ram = ram if self.low_ram is None else min(self.low_ram, ram)
        need(size <= 2 * GIB and free >= 4 * GIB and ram >= 4 * GIB, "scratch, disk or RAM guard")
        need(time.monotonic() - self.start < 26*60, "overall command deadline")

    def run(self, label, args, env, cwd, timeout):
        self.check()
        start = time.monotonic()
        tmp = self.scratch / (label+".raw")
        guard = None
        with tmp.open("xb") as fd:
            p = subprocess.Popen([str(x) for x in args], cwd=cwd, env=env, stdout=fd, stderr=subprocess.STDOUT, start_new_session=True)
            try:
                while p.poll() is None:
                    self.check()
                    need(time.monotonic()-start <= timeout, "command timeout")
                    need(tmp.stat().st_size <= 1 << 20, "raw log size guard")
                    time.sleep(0.5)
            except BaseException as e:
                guard = str(e) if isinstance(e, RuntimeError) else "guard interruption"
                if p.poll() is None:
                    try:
                        os.killpg(p.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            code = p.wait()
        size=tmp.stat().st_size
        with tmp.open("rb") as rawfile:
            raw_sha=hashlib.file_digest(rawfile, "sha256").hexdigest()
            if size > 1 << 20:
                guard = guard or "raw log size guard"
                rawfile.seek(-16000, os.SEEK_END)
            else:
                rawfile.seek(0)
            output=rawfile.read().decode(errors="replace")
        # Keep the digest of all original bytes. Persist only a path-redacted tail.
        safe = output
        for root in self.roots:
            safe = safe.replace(root, "<path>")
        safe = re.sub(r"(?<![A-Za-z0-9])/(?:home|opt|tmp|usr|var)/[^\s:)'\"]+", "<path>", safe)
        clean = safe[-16000:]
        (self.out/(label+".log")).write_text(clean)
        self.steps.append({"name":label, "exit":code, "guard":guard, "seconds":round(time.monotonic()-start, 2), "raw_sha256":raw_sha, "raw_bytes":size, "retained_log_sha256":digest(clean.encode())})
        print("W03_STAGE "+json.dumps({"name":label,"exit":code,"guard":guard},sort_keys=True),flush=True)
        need(guard is None and code == 0, label + " failed" + (": "+guard if guard else ""))
        self.check()
        return output

def git(src, *args):
    return subprocess.check_output(["git","-C",str(src),*args],text=True).strip()

def main():
    p = argparse.ArgumentParser()
    for k in ("source","materials","scratch","out"):
        p.add_argument("--"+k, required=True, type=Path)
    a = p.parse_args()
    src, mat, scratch, out = (getattr(a,k).resolve() for k in ("source","materials","scratch","out"))
    scratch.mkdir(exist_ok=False); out.mkdir(exist_ok=False)
    m = Monitor(scratch,out,[src,mat,scratch,out,os.environ.get("GITHUB_WORKSPACE"),os.environ.get("RUNNER_TEMP"),os.environ.get("HOME")])
    r = {"schema":1,"status":"not_verified","candidate_adopted":False,"baseline":BASE,"baseline_tree":BASE_TREE,"candidate_tree":TREE,"patch_sha256":PATCH,"exact_tests":[]}
    err = None
    try:
        pins = json.loads((mat/"materials-sha256.json").read_text())
        need(pins == {k:v for k,v in manifest(mat).items() if k != "materials-sha256.json"}, "immutable material inventory")
        need(git(src,"rev-parse","HEAD")==BASE and git(src,"rev-parse","HEAD^{tree}")==BASE_TREE and not git(src,"status","--porcelain"), "immutable checkout")
        patch = scratch/"candidate.patch"
        patch.write_bytes(base64.b64decode((mat/"candidate.patch.b64").read_bytes().replace(b"\n",b""), validate=True))
        need(sha(patch)==PATCH and sha(src/"Cargo.lock")==LOCK, "patch or lock pin")
        temp = scratch/"tmp";temp.mkdir()
        env = {k:os.environ[k] for k in ("PATH","HOME","LANG","SSL_CERT_FILE","SSL_CERT_DIR") if k in os.environ}
        env.update(RUSTUP_HOME=str(scratch/"rustup"),CARGO_HOME=str(scratch/"cargo"),TMPDIR=str(temp),
                   RUSTUP_TOOLCHAIN="1.101.0",RUSTFLAGS="-C debuginfo=0",CARGO_INCREMENTAL="0",
                   CARGO_PROFILE_DEV_DEBUG="0",CARGO_PROFILE_TEST_DEBUG="0",CARGO_PROFILE_RELEASE_DEBUG="0",CARGO_BUILD_JOBS="2",
                   PYTHONDONTWRITEBYTECODE="1",LC_ALL="C",TZ="UTC")
        m.run("patch-check",["git","apply","--check","--index",patch],env,src,30)
        m.run("patch-apply",["git","apply","--index","--whitespace=error-all",patch],env,src,30)
        need(git(src,"write-tree")==TREE and set(git(src,"diff","--cached","--name-only").splitlines())==set(EXPECTED), "unapproved tree or paths")
        need(all(sha(src/k)==v for k,v in EXPECTED.items()) and sha(src/"Cargo.lock")==LOCK, "candidate source/lock mismatch")
        r["changed_file_sha256"] = EXPECTED
        r["compiler_cargo_lock_sha256"] = LOCK
        m.run("install-toolchain",["rustup","toolchain","install","1.101.0","--profile","minimal","--target","wasm32-wasip2","--no-self-update"],env,src,230)
        rust = m.run("rustc",["rustc","-Vv"],env,src,30)
        cargo = m.run("cargo",["cargo","-V"],env,src,30).strip()
        need("release: 1.101.0\n" in rust and "commit-hash: "+RUST+"\n" in rust and "host: "+HOST+"\n" in rust and cargo=="cargo 1.101.0 (6b5fa4792 2026-12-16)", "toolchain pin")
        r["toolchain"]={"rust_commit":RUST,"host":HOST,"cargo":cargo,"flags":env["RUSTFLAGS"]}
        m.run("fetch-locked",["cargo","fetch","--locked","--target",HOST],env,src,180)
        env["CARGO_NET_OFFLINE"]="true"
        target=scratch/"compiler-target"
        ct=["--locked","--offline","--features","wit","--target-dir",str(target)]
        need(not target.exists(), "compiler target was not empty")
        build_log=m.run("build-fresh-compiler",["cargo","build",*ct,"--bin","igata"],env,src,480)
        compiler=target/"debug/igata"
        r["fresh_compiler_sha256"]=fresh_build(build_log,compiler)
        for name in TESTS:
            check_compiler(compiler,r["fresh_compiler_sha256"])
            log=m.run("test-"+name,["cargo","test",*ct,"--test","component",name,"--","--exact","--test-threads=1"],env,src,270)
            r["exact_tests"].append(exact_test(name,log))
            check_compiler(compiler,r["fresh_compiler_sha256"])
        guest=scratch/"guest"; wat=src/"tests/guests/preview2-seed.wat"; driver=src/"tests/fixtures/preview2-seed.in"
        m.run("generate-split0",[compiler,"compile",wat,"-o",guest,"--jobs","1","--split-crates","0"],env,src,75)
        check_compiler(compiler,r["fresh_compiler_sha256"])
        files=manifest(guest)
        need((guest/"src/lib.rs").read_bytes().count((src/"src/component/preview.in").read_bytes()) == 1, "fresh unmodified generated runtime not identical to candidate")
        need("Cargo.lock" not in files and "src/main.rs" not in files and {"Cargo.toml","src/lib.rs","src/part0.rs"} <= files.keys(), "unexpected generated layout")
        r["genuine_generated_sha256"]=files
        (guest/"src/main.rs").write_bytes(driver.read_bytes())
        actual_guest(files,manifest(guest),EXPECTED["tests/fixtures/preview2-seed.in"])
        m.run("guest-lock",["cargo","generate-lockfile","--offline"],env,guest,45)
        r["guest_cargo_lock_sha256"]=sha(guest/"Cargo.lock")
        metadata=m.run("guest-graph",["cargo","metadata","--locked","--offline","--format-version","1"],env,guest,45)
        r["ordinary_guest_graph"]=package_names(metadata,guest)
        # Keep target outside the generated source tree.
        gt=scratch/"guest-target"
        m.run("guest-cargo-run",["cargo","run","--offline","--locked","--release","--target-dir",gt],env,guest,150)
        final=manifest(guest); expected=dict(files);expected.update({"src/main.rs":sha(driver),"Cargo.lock":r["guest_cargo_lock_sha256"]})
        need(expected==final, "ordinary build modified generated material")
        r["guest_final_sha256"]=final
        r["guest_binary_sha256"]=sha(gt/"release/igata-guest")
        r["configurations"]=5; r["assertions"]=50
        # The script itself checks exact stdout, stderr marker and immutable mount bytes.
        check_compiler(compiler,r["fresh_compiler_sha256"])
        log=m.run("existing-wasip2-command",["bash","scripts/wasip2.sh"],dict(env,IGATA_BIN=str(compiler)),src,240)
        need(log.splitlines().count("WASI 0.2 command passed")==1 and "bytes=10" in log.splitlines(), "existing command oracle missing")
        check_compiler(compiler,r["fresh_compiler_sha256"])
        r["wasip2_oracles"]={"command_exit":0,"stdout_exact":True,"stderr_marker":True,"mounted_file_unchanged":True}
        need(git(src,"write-tree")==TREE and not git(src,"diff","--name-only") and sha(src/"Cargo.lock")==LOCK, "source drift")
        need(all(x["name"]==y for x,y in zip(r["exact_tests"],TESTS)) and len(r["exact_tests"])==len(TESTS), "regression gate inventory")
        m.check()
        r["status"]="fresh_selected_gates_passed"
    except Exception as e:
        err = str(e) if isinstance(e, RuntimeError) else type(e).__name__
        r["failure"]=err
    finally:
        r["steps"]=m.steps; r["peak_scratch_physical_bytes"]=m.peak; r["minimum_available_disk_bytes"]=m.low_free; r["minimum_available_ram_bytes"]=m.low_ram
        write(out/"receipt.json",r)
    print("W03_FINAL "+report_summary(r),flush=True)
    return 1 if err else 0

if __name__=="__main__":
    raise SystemExit(main())
