#!/usr/bin/env python3
"""Prove exact generated native address calculation and checked mutable window."""
from __future__ import annotations
import argparse
import json
import pathlib
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from verify_chain import digest, function_parts, replace_once

WAT = b'(module (memory 1) (func (export "memory_roundtrip") (param i32 i32) (result i32) local.get 0 local.get 1 i32.store local.get 0 i32.load))\n'
ADDRESS_SIG = "fn effective_address(addr: u64, offset: u64) -> Result<usize, Trap>"
WINDOW_SIG = """pub fn checked_window(
        memory: &mut [u8],
        addr: u64,
        offset: u64,
        len: usize,
    ) -> Result<&mut [u8], Trap>"""
LOAD_SIG = "pub fn load_from(memory: &[u8], op: u8, addr: u64, offset: u64) -> Result<u64, Trap>"
STORE_SIG = """pub fn store_to(
        memory: &mut [u8],
        op: u8,
        addr: u64,
        offset: u64,
        value: u64,
    ) -> Result<(), Trap>"""
ADDRESS_CONTRACT = """
    ensures
        if addr as int + offset as int <= usize::MAX as int {
            result == Ok((addr as int + offset as int) as usize)
        } else {
            result == Err(Trap::MemoryOutOfBounds)
        },
"""
ADDRESS_CLOSURE = """|n: u64| -> (r: Option<usize>)
            ensures if n as int <= usize::MAX as int { r == Some(n as usize) } else { r == None },
            { usize::try_from(n).ok() }"""
WINDOW_CONTRACT = """
    requires old(memory)@.len() <= usize::MAX as nat,
    ensures
        if addr as int + offset as int + len as int <= old(memory)@.len() {
            match result {
                Ok(span) => span@ == old(memory)@.subrange(addr as int + offset as int,
                       addr as int + offset as int + len as int)
                    && final(span)@.len() == len
                    && final(memory)@ == old(memory)@.subrange(0, addr as int + offset as int)
                         + final(span)@
                         + old(memory)@.subrange(addr as int + offset as int + len as int,
                             old(memory)@.len() as int),
                Err(_) => false,
            }
        } else {
            result is Err && result->Err_0 == Trap::MemoryOutOfBounds
                && final(memory)@ == old(memory)@
        },
"""
WINDOW_CLOSURE = """|m: &mut [u8]| -> (r: Option<&mut [u8]>)
                ensures
                    if len <= old(m)@.len() {
                        match r {
                            Some(span) => span@ == old(m)@.subrange(0, len as int)
                                && final(span)@.len() == len
                                && final(m)@ == final(span)@ + old(m)@.subrange(len as int, old(m)@.len() as int),
                            None => false,
                        }
                    } else {
                        r is None && final(m)@ == old(m)@
                    },
                { m.get_mut(..len) }"""

def overlay(address, window):
    address_signature, address_body = address
    window_signature, window_body = window
    a = replace_once(address_body, "|n| usize::try_from(n).ok()", ADDRESS_CLOSURE)
    w = replace_once(window_body, "|m| m.get_mut(..len)", WINDOW_CLOSURE)
    if (replace_once(a, ADDRESS_CLOSURE, "|n| usize::try_from(n).ok()") != address_body
        or replace_once(w, WINDOW_CLOSURE, "|m| m.get_mut(..len)") != window_body):
        raise ValueError("closure contract erasure changed actual helper body")
    return ("use vstd::prelude::*;\nverus! {\npub enum Trap { MemoryOutOfBounds }\n"
        + address_signature.replace("-> Result<usize, Trap>", "-> (result: Result<usize, Trap>)")
        + ADDRESS_CONTRACT + a + "\npub struct Runtime {}\nimpl Runtime {\n"
        + window_signature.replace("-> Result<&mut [u8], Trap>", "-> (result: Result<&mut [u8], Trap>)")
        + WINDOW_CONTRACT + w + "\n}\n}\n")

def verify(verus, path, expected, timeout):
    proc = subprocess.run([str(verus), "--crate-type", "lib", "--num-threads", "1",
        "--no-cheating", path.name], cwd=path.parent, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, timeout=timeout, check=False)
    print(proc.stdout, end="")
    path.with_suffix(".log").write_text(proc.stdout)
    match = re.search(r"verification results:: (\d+) verified, (\d+) errors", proc.stdout)
    if match is None:
        raise RuntimeError("missing verifier result")
    verified, errors = map(int, match.groups())
    if expected is None:
        if proc.returncode != 0 or verified != 2 or errors != 0:
            raise RuntimeError("native helper proof failed")
    elif (proc.returncode != 1 or verified != 1 or errors != 1 or expected not in proc.stdout
          or path.name not in proc.stdout):
        raise RuntimeError("negative helper proof failed for unexpected reason")
    return {"exit": proc.returncode, "verified": verified, "errors": errors,
        "expected_diagnostic": expected, "log_sha256": digest(proc.stdout.encode())}

def run(args, output):
    output.mkdir(parents=True, exist_ok=False)
    wat = output / "input.wat"
    wat.write_bytes(WAT)
    guest = output / "guest"
    subprocess.run([str(args.igata_bin), "compile", str(wat), "-o", str(guest)],
        timeout=args.timeout, check=True)
    runtime_path = guest / "src/runtime.rs"
    runtime = runtime_path.read_bytes()
    original = {name: (guest / name).read_bytes() for name in ("Cargo.toml", "src/part0.rs", "src/lib.rs")}
    address = function_parts(runtime.decode(), ADDRESS_SIG)
    window = function_parts(runtime.decode(), WINDOW_SIG)
    load = function_parts(runtime.decode(), LOAD_SIG)
    store = function_parts(runtime.decode(), STORE_SIG)
    positive = overlay(address, window)
    proof = output / "proof"
    proof.mkdir()
    candidates = {
        "positive": (positive, None),
        "wrong_address": (replace_once(positive, "addr.checked_add(offset)", "addr.checked_sub(offset)"),
            "postcondition not satisfied"),
        "wrong_window": (replace_once(positive, "{ m.get_mut(..len) }", "{ m.get_mut(..0) }"),
            "unable to prove post-condition of closure"),
    }
    results = {}
    for name, (source, failure) in candidates.items():
        file = proof / f"{name}.rs"
        file.write_text(source)
        results[name] = verify(args.verus, file, failure, args.timeout)
    evidence = {
        "scope": "actual effective_address and checked_window bodies, closure contracts erased byte-exactly; arbitrary valid Rust slice, u64 addr/offset, usize len, prophetic returned borrow content and unrelated byte preservation",
        "expected_slice_length_domain": "original slice length <= usize::MAX",
        "unproved_native_helpers": ["load_from", "store_to"],
        "unproved_emitted_memory_dispatcher": True,
        "igata_binary_sha256": digest(args.igata_bin.read_bytes()),
        "wat_sha256": digest(WAT),
        "native_runtime_source_sha256": digest(runtime),
        "emitted_part_sha256": digest(original["src/part0.rs"]),
        "ordinary_library_sha256": digest(original["src/lib.rs"]),
        "ordinary_manifest_sha256": digest(original["Cargo.toml"]),
        "actual_address_body_sha256": digest(address[1].encode()),
        "actual_window_body_sha256": digest(window[1].encode()),
        "actual_load_body_sha256": digest(load[1].encode()),
        "actual_store_body_sha256": digest(store[1].encode()),
        "verifier_version": subprocess.check_output([str(args.verus), "--version"], text=True).strip(),
        "results": results,
    }
    if args.probe_unproved_native:
        # This is only a feature-support probe, not a semantic proof.
        file = proof / "native_unproved_probe.rs"
        file.write_text("use vstd::prelude::*;\nverus! { pub enum Trap { MemoryOutOfBounds, Unreachable }\npub struct Runtime {}\n"
            + "".join(address) + "\nimpl Runtime {\n" + "\n".join("".join(p) for p in (window,load,store))
            + "\n}\n}\n")
        p = subprocess.run([str(args.verus), "--crate-type", "lib", "--num-threads", "1", "--no-cheating", file.name],
            cwd=proof, timeout=args.timeout, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        file.with_suffix(".log").write_text(p.stdout)
        print(p.stdout, end="")
        evidence["native_feature_support_probe"] = {
            "exit": p.returncode, "not_a_semantic_proof": True,
            "unsupported_first_chunk": "first_chunk" in p.stdout and "not supported" in p.stdout,
            "unsupported_byte_conversion": "to_le_bytes" in p.stdout and "not supported" in p.stdout,
            "log_sha256": digest(p.stdout.encode()),
        }
    if runtime_path.read_bytes() != runtime or any((guest / name).read_bytes() != old for name, old in original.items()):
        raise RuntimeError("proof modified real generated sources")
    (output / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--igata-bin", type=pathlib.Path, required=True)
    parser.add_argument("--verus", type=pathlib.Path, required=True)
    parser.add_argument("--output", type=pathlib.Path)
    parser.add_argument("--timeout", type=int, default=120)
    parser.add_argument("--probe-unproved-native", action="store_true")
    args = parser.parse_args()
    args.igata_bin = args.igata_bin.resolve(strict=True)
    args.verus = args.verus.resolve(strict=True)
    if args.output:
        run(args, args.output.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="igata-memory-native-proof-") as tmp:
            run(args, pathlib.Path(tmp) / "result")

if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, ValueError, subprocess.SubprocessError) as e:
        print(f"native helper proof failed: {e}", file=sys.stderr)
        raise SystemExit(1)
