"""Windows-only actual diagnostic retry: preserve original strict gates."""
from __future__ import annotations
import argparse, importlib.util, json, os, platform, re, subprocess
from pathlib import Path

spec=importlib.util.spec_from_file_location("native_checks",Path(__file__).with_name("windows-native-check.py"))
native=importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)
PIN=native.PIN
RUST_COMMIT=native.RUST_COMMIT
TARGETS=native.TARGETS
NODE=native.NODE
TEST_TARGETS=native.TEST_TARGETS
CASE_FILES=native.CASE_FILES
EXPECTED_CASE_COUNTS=native.EXPECTED_CASE_COUNTS
sha=native.sha
pe_machine=native.pe_machine
build_artifacts=native.build_artifacts
inventory=native.inventory

NAME=r"[A-Za-z0-9_:.-]{1,180}"
SAFE_VALUE=re.compile(r"^[A-Za-z0-9_.,:(){} \[\]<>+\-!=]{1,200}$")
PATHLIKE=re.compile(r"(?i)([a-z]:[\\/]|/users/|/home/|/workspace/|\\\\|[a-z0-9_]*token(?:=|:)|secret(?:=|:)|password(?:=|:)|BEGIN .*PRIVATE KEY)")

def failure_summary(label: str, code: int, stdout: bytes, stderr: bytes) -> str:
    text=(stdout+b"\n"+stderr).decode("utf-8","replace").replace("\r","")
    failed=sorted(set(re.findall(r"(?m)^test ("+NAME+r") \.\.\. FAILED$",text)))
    assertions=[]
    for line in text.splitlines():
        line=line.strip()
        panic=re.fullmatch(r"thread '("+NAME+r")'[^\n]*panicked at .*?([A-Za-z0-9_.-]+:[0-9]+:[0-9]+):",line)
        if panic:
            detail="panic "+panic[1]+" at "+panic[2]
        elif line.startswith(("assertion failed:", "assertion `left == right` failed", "assertion `left != right` failed",
                              "called `Result::unwrap()` on an `Err` value:", "called `Option::unwrap()` on a `None` value")):
            detail=line[:350]
            if PATHLIKE.search(detail):detail=detail.split(":",1)[0]+": <redacted path-bearing assertion>"
        elif line.startswith(("left:","right:")):
            prefix,value=line.split(":",1)
            value=value.strip()
            if PATHLIKE.search(value) or not SAFE_VALUE.fullmatch(value):
                detail=prefix+": <redacted non-scalar diagnostic>"
            else:detail=prefix+": "+value
        else:continue
        if detail not in assertions:assertions.append(detail)
    record={"stage":label,"exit":code,"failed_tests":failed[:20],"failure_assertions":assertions[:20],
            "raw_logs_preserved":True}
    line="IGATA_WINDOWS_NATIVE_FAILURE "+json.dumps(record,separators=(",",":"),ensure_ascii=True)
    while len(line.encode())>4096 and (record["failure_assertions"] or record["failed_tests"]):
        if record["failure_assertions"]:record["failure_assertions"].pop()
        else:record["failed_tests"].pop()
        line="IGATA_WINDOWS_NATIVE_FAILURE "+json.dumps(record,separators=(",",":"),ensure_ascii=True)
    if len(line.encode())>4096:raise ValueError("native failure report exceeds bound")
    return line


def output_shape(text: str) -> dict:
    rows=re.findall(r"IGATA_OUTPUT_PATH_SHAPE root_verbatim=(true|false) old_join_has_parent=(true|false) raw_has_parent=(true|false)(?:\r?\n|$)",text)
    if len(rows)!=1:
        raise ValueError("absent or duplicate native output path shape")
    verbatim,old,raw=(v=="true" for v in rows[0])
    return {"root_verbatim":verbatim,"old_join_has_parent":old,"raw_has_parent":raw}


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--target", choices=tuple(TARGETS), required=True)
    p.add_argument("--node", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    args = p.parse_args()
    root = Path(__file__).resolve().parents[1]
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    arch, node_arch, rust_arch, machine, node_sha = TARGETS[args.target]
    logs = {}

    def command(label, cmd, timeout=1200):
        process = subprocess.run([str(s) for s in cmd], cwd=root,
                                 capture_output=True, timeout=timeout)
        stdout = out / (label + ".stdout.log")
        stderr = out / (label + ".stderr.log")
        stdout.write_bytes(process.stdout)
        stderr.write_bytes(process.stderr)
        logs[label] = {"exit": process.returncode, "stdout_sha256": sha(stdout), "stderr_sha256": sha(stderr)}
        if process.returncode:
            print(failure_summary(label,process.returncode,process.stdout,process.stderr),flush=True)
            raise RuntimeError(label + " failed")
        return process.stdout.decode("utf-8", "strict").replace("\r\n", "\n")

    receipt = {"status": "not_verified", "target": args.target, "test_cases": {}, "logs": logs}
    try:
        if platform.system() != "Windows" or os.environ.get("RUNNER_ARCH") != arch:
            raise ValueError("runner is not selected native Windows architecture")
        if os.environ.get("NATIVE_OS_ARCH", "").upper() != arch:
            raise ValueError("Windows OS native architecture mismatch")
        if os.environ.get("RUSTUP_TOOLCHAIN") != f"{PIN}-{args.target}" or os.environ.get("CARGO_BUILD_TARGET") != args.target:
            raise ValueError("unfixed native Rust/Cargo toolchain")
        if os.environ.get("CARGO_NET_OFFLINE") != "true":
            raise ValueError("test runs must be offline")
        rust = command("rustc", ["rustc", "-Vv"])
        cfg = command("rust-config", ["rustc", "--print", "cfg", "--target", args.target])
        cargo = command("cargo", ["cargo", "-V"])
        if (f"host: {args.target}\n" not in rust or f"commit-hash: {RUST_COMMIT}\n" not in rust
                or "release: 1.101.0\n" not in rust or f'target_arch="{rust_arch}"\n' not in cfg
                or 'target_os="windows"\n' not in cfg or not cargo.startswith("cargo 1.101.0 ")):
            raise ValueError("native Rust identity mismatch")
        rust_path = Path(command("rustc-path", ["rustup", "which", "rustc"]).strip())
        if pe_machine(rust_path) != machine:
            raise ValueError("Rust compiler is an emulated/wrong machine executable")
        node = args.node.resolve(strict=True)
        if sha(node) != node_sha or pe_machine(node) != machine:
            raise ValueError("Node official executable digest/architecture mismatch")
        node_id = command("node", [node, "-p", "process.version+' '+process.platform+' '+process.arch"]).strip()
        if node_id != f"{NODE} win32 {node_arch}":
            raise ValueError("Node actual native identity mismatch")
        # Existing tests spawn 'node' and the pinned cargo from PATH. Confirm the
        # resolved node is exactly the previously verified executable.
        import shutil
        if Path(shutil.which("node") or "").resolve() != node:
            raise ValueError("test subprocess PATH resolves different Node")
        receipt.update({"rustc": rust, "cargo": cargo.strip(), "node": node_id,
                        "node_sha256": node_sha, "rustc_machine": machine})
        build = out / "build"
        flags = ["cargo", "test", "--locked", "--offline", "--features", "native-simd", "--lib"]
        for name in CASE_FILES:
            flags.extend(["--test", name])
        flags += ["--target", args.target, "--target-dir", build, "--no-run", "--message-format=json"]
        log = command("build", flags)
        tests, compiler = build_artifacts(log, build, machine)
        receipt["native_compiler"] = {"sha256": sha(compiler), "pe_machine": pe_machine(compiler)}
        # Run this exact existing test separately to capture only path-shape
        # booleans, and still execute all original complete native inventories.
        shape_ok=False
        shape_label="igata-output-path-shape"
        try:
            executable=tests["igata"]
            digest=sha(executable)
            shape_log=command(shape_label,[executable,"--exact","output::tests::nested_crates_and_publish_rollback","--nocapture","--test-threads=1"])
            shape=output_shape(shape_log)
            receipt["output_path_shape"]=shape
            if (shape!={"root_verbatim":True,"old_join_has_parent":False,"raw_has_parent":True}
                    or not re.search(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out;",shape_log)
                    or sha(executable)!=digest or pe_machine(executable)!=machine):
                raise ValueError("actual path shape or exact invalid-component oracle failed")
            shape_ok=True
        except (RuntimeError,ValueError,TypeError,OSError,subprocess.SubprocessError,UnicodeError) as exc:
            receipt["output_path_shape_failure_type"]=type(exc).__name__
            log_path=out/(shape_label+".stdout.log")
            if log_path.is_file():
                try:receipt["output_path_shape"]=output_shape(log_path.read_text(errors="replace"))
                except ValueError:pass
        if "output_path_shape" in receipt:
            print("IGATA_WINDOWS_NATIVE_OUTPUT_PATH_SHAPE "+json.dumps(receipt["output_path_shape"],separators=(",",":")),flush=True)
        receipt["output_path_shape_pass"]=shape_ok
        all_pass=shape_ok
        for name in sorted(tests):
            try:
                executable = tests[name]
                digest = sha(executable)
                listing = command(name+"-list", [executable, "--list"])
                actual = command(name+"-run", [executable, "--test-threads=1"])
                cases = inventory(listing, actual)
                if name in CASE_FILES:
                    src = root / "tests" / (name + ".rs")
                    expected = re.findall(r"(?m)^#\[test\]\s*\nfn (\w+)\(", src.read_text())
                    if len(expected) != EXPECTED_CASE_COUNTS[name] or sorted(expected) != cases:
                        raise ValueError("existing integration test source/actual names mismatch")
                if sha(executable) != digest or pe_machine(executable) != machine:
                    raise ValueError("test executable identity changed during run")
                receipt["test_cases"][name] = {"passed":len(cases), "failed":0,
                    "ignored":0, "filtered":0, "names":cases, "exe_sha256":digest, "pe_machine":machine}
                print(f"IGATA_NATIVE_WINDOWS {args.target} {name}: {len(cases)} passed, 0 failed, 0 ignored, 0 filtered", flush=True)
            except (RuntimeError,ValueError,TypeError,OSError,subprocess.SubprocessError,UnicodeError) as exc:
                all_pass=False
                receipt["test_cases"][name]={"status":"fail","failure_type":type(exc).__name__,
                    "actual_test_passed":False}
                print(f"IGATA_NATIVE_WINDOWS {args.target} {name}: not verified ({type(exc).__name__})",flush=True)
        if not all_pass:
            raise RuntimeError("one or more exact native suites failed")
        if set(receipt["test_cases"]) != TEST_TARGETS:
            raise ValueError("incomplete actual Windows test suites")
        receipt["status"] = "verified_native_windows_selected_tests"
    finally:
        receipt["checkout"] = subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip()
        receipt["cargo_lock_sha256"] = sha(root/"Cargo.lock")
        (out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf-8")


if __name__ == "__main__":
    main()
