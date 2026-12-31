#!/usr/bin/env python3
"""Generate and verify a proof-only overlay of the actual exported chain.

The supported cut is deliberately narrow and fail-closed. The source Wasm
instruction list and the emitted signatures must match the tracked proof.
No generated executable source file is edited; negative variants are made
only inside the proof output directory.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
HERE = ROOT / "verification"

EXPECTED_CHAIN = """(func (export "chain") (param i32) (result i32)
local.get 0 i32.const 0 i32.add i32.const -1 i32.and i32.const 1 i32.mul i32.const 64 i32.rotl)"""
LEAF_SIG = "fn leaf0(x:&mut[u64])"
DISPATCH_SIG = "pub fn f0(rt:&mut Runtime,x:&mut [u64],hi:&mut [u64],mut pc:usize,base:usize)->Result<Step,Trap>"
LEAF_CONTRACT = """
    requires old(x)@.len() == 3,
    ensures leaf_slots(old(x)@, final(x)@),
"""
DISPATCH_CONTRACT = """
    ensures
        final(hi)@ == old(hi)@,
        final(rt).memory@ == old(rt).memory@,
        final(rt).globals@ == old(rt).globals@,
        if old(x)@.len() != 3 {
            result == Err(Trap::StackOverflow)
                && final(x)@ == old(x)@
                && final(rt).fuel == old(rt).fuel
        } else if pc != 0 {
            result == Err(Trap::Unreachable)
                && final(x)@ == old(x)@
                && final(rt).fuel == old(rt).fuel
        } else if old(rt).fuel < 9 {
            result == Err(Trap::FuelExhausted)
                && final(x)@ == old(x)@
                && final(rt).fuel == old(rt).fuel
        } else if old(rt).fuel == 9 {
            result == Err(Trap::FuelExhausted)
                && leaf_slots(old(x)@, final(x)@)
                && final(rt).fuel == 0
        } else {
            result == Ok(Step::Return)
                && leaf_slots(old(x)@, final(x)@)
                && final(rt).fuel == old(rt).fuel - 10
        },
"""


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def balanced_end(text: str, begin: int, opening: str, closing: str) -> int:
    depth = 0
    for offset in range(begin, len(text)):
        if text[offset] == opening:
            depth += 1
        elif text[offset] == closing:
            depth -= 1
            if depth == 0:
                return offset + 1
    raise ValueError("unterminated fixture/function")


def normalize(text: str) -> str:
    return " ".join(text.split())


def chain_fixture() -> bytes:
    source = (ROOT / "tests/optimizer.rs").read_text()
    marker = '(func (export "chain")'
    if source.count(marker) != 1:
        raise ValueError("expected exactly one canonical chain export")
    begin = source.index(marker)
    actual = source[begin:balanced_end(source, begin, "(", ")")]
    if normalize(actual) != normalize(EXPECTED_CHAIN):
        raise ValueError("source chain differs from independent proof scope")
    return ("(module " + normalize(actual) + ")\n").encode()


def function_parts(text: str, signature: str) -> tuple[str, str]:
    # The current emitter emits this tiny, known Rust signature without
    # comments/strings inside its braces. Refuse other signatures instead of
    # inventing annotations for unfamiliar output.
    pattern = re.escape(signature) + r"\s*\{"
    matches = list(re.finditer(pattern, text))
    if len(matches) != 1:
        raise ValueError(f"expected exactly one emitted signature: {signature}")
    match = matches[0]
    start = text.index("{", match.start())
    return text[match.start():start], text[start:balanced_end(text, start, "{", "}")]


def overlay(template: str, leaf: tuple[str, str], dispatch: tuple[str, str]) -> str:
    leaf_signature, leaf_body = leaf
    dispatch_signature, dispatch_body = dispatch
    # Verus names the return value in the signature rather than altering
    # the executable return type or any body token.
    annotated_dispatch = dispatch_signature.replace(
        "->Result<Step,Trap>", "->(result: Result<Step, Trap>)", 1
    )
    return template.replace(
        "// @EMITTED_LEAF@", leaf_signature + LEAF_CONTRACT + leaf_body
    ).replace(
        "// @EMITTED_DISPATCH@",
        annotated_dispatch + DISPATCH_CONTRACT + dispatch_body,
    )


def replace_once(body: str, old: str, new: str) -> str:
    if body.count(old) != 1:
        raise ValueError("intended negative mutation does not match emitted body once")
    return body.replace(old, new, 1)


def verify(verus: pathlib.Path, file: pathlib.Path, expected_bad_function: str | None, timeout: int) -> dict:
    result = subprocess.run(
        [str(verus), "--crate-type", "lib", "--num-threads", "1", "--no-cheating", file.name],
        cwd=file.parent,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        timeout=timeout, check=False,
    )
    print(result.stdout, end="")
    status = re.search(r"verification results:: (\d+) verified, (\d+) errors", result.stdout)
    if status is None:
        raise RuntimeError("missing verification summary; not a proof result")
    verified, errors = map(int, status.groups())
    file.with_suffix(".log").write_text(result.stdout)
    if expected_bad_function is not None:
        if (result.returncode != 1 or errors != 1 or "postcondition not satisfied" not in result.stdout
                or expected_bad_function not in result.stdout or file.name not in result.stdout):
            raise RuntimeError(f"negative did not fail its proof obligation (exit {result.returncode})")
    elif result.returncode != 0 or verified == 0 or errors != 0:
        raise RuntimeError(f"positive verification failed (exit {result.returncode})")
    return {"exit": result.returncode, "verified": verified, "errors": errors,
            "expected_bad_function": expected_bad_function, "log_sha256": digest(result.stdout.encode())}


def run(args: argparse.Namespace, output: pathlib.Path) -> None:
    output.mkdir(parents=True, exist_ok=False)
    wat = chain_fixture()
    wat_file = output / "chain.wat"
    wat_file.write_bytes(wat)
    guest = output / "guest"
    subprocess.run(
        [str(args.igata_bin), "compile", str(wat_file), "-o", str(guest)],
        check=True, timeout=args.timeout,
    )
    parts = sorted((guest / "src").glob("part*.rs"))
    if len(parts) != 1:
        raise ValueError("expected single emitted part for this proof cut")
    part_data = parts[0].read_bytes()
    part = part_data.decode()
    leaf = function_parts(part, LEAF_SIG)
    dispatch = function_parts(part, DISPATCH_SIG)
    original_manifest = (guest / "Cargo.toml").read_bytes()
    semantics = args.semantics.read_bytes()
    template = (HERE / "chain_template.rs").read_text()
    proof_dir = output / "proof"
    proof_dir.mkdir()
    (proof_dir / "wasm_semantics.rs").write_bytes(semantics)

    candidates = {
        "chain_positive": (leaf, dispatch),
        "chain_wrong_value": (
            (leaf[0], replace_once(leaf[1],
                "x[1]=x[0] as u32 as u64;", "x[1]=(x[0] as u32 as u64)^1;")),
            dispatch,
        ),
        "chain_wrong_fuel": (
            leaf,
            (dispatch[0], replace_once(dispatch[1], "rt.tick(9)?;", "rt.tick(8)?;")),
        ),
    }
    results = {}
    for name, (candidate_leaf, candidate_dispatch) in candidates.items():
        path = proof_dir / f"{name}.rs"
        text = overlay(template, candidate_leaf, candidate_dispatch)
        if candidate_leaf[1] not in text or candidate_dispatch[1] not in text:
            raise ValueError("overlay did not preserve emitted body")
        path.write_text(text)
        expected_bad = {"chain_wrong_value": "fn leaf0", "chain_wrong_fuel": "fn f0"}.get(name)
        results[name] = verify(args.verus, path, expected_bad, args.timeout)
        if expected_bad is not None and results[name]["verified"] != results["chain_positive"]["verified"] - 1:
            raise RuntimeError("negative did not reject exactly its intended single proof obligation")
    if parts[0].read_bytes() != part_data or (guest / "Cargo.toml").read_bytes() != original_manifest:
        raise RuntimeError("proof changed ordinary generated source or manifest")
    evidence = {
        "scope": "exact chain emitted bodies; dispatcher verified against no-interruption model, native Runtime refinement pending",
        "input_wat_sha256": digest(wat),
        "igata_binary_sha256": digest(args.igata_bin.read_bytes()),
        "emitted_part_sha256": digest(part_data),
        "emitted_leaf_body_sha256": digest(leaf[1].encode()),
        "emitted_dispatch_body_sha256": digest(dispatch[1].encode()),
        "ordinary_manifest_sha256": digest(original_manifest),
        "independent_semantics_sha256": digest(semantics),
        "verifier_version": subprocess.check_output([str(args.verus), "--version"], text=True).strip(),
        "results": results,
    }
    (output / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n")
    print(json.dumps(evidence, indent=2))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--igata-bin", type=pathlib.Path, required=True)
    parser.add_argument("--verus", type=pathlib.Path, required=True)
    parser.add_argument("--semantics", type=pathlib.Path, default=HERE / "wasm_semantics.rs")
    parser.add_argument("--output", type=pathlib.Path, help="keep a new output directory")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    args.igata_bin = args.igata_bin.resolve()
    args.verus = args.verus.resolve()
    args.semantics = args.semantics.resolve()
    if args.output:
        run(args, args.output.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="igata-chain-proof-") as temp:
            run(args, pathlib.Path(temp) / "result")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"chain proof failed: {error}", file=sys.stderr)
        raise SystemExit(1)
