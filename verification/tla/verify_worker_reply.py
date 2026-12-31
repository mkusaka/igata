#!/usr/bin/env python3
"""Check actual Reply field fragments against the verified temporal model."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
from verify_worker import source_pin

PUBLISH = "                state.result = Some(value);\n                state.waker.take()"
CONSUME = "state.result.take()"
# Verify both exact complete critical section and ordering of subsequent
# calls; only the field statements are submitted to Verus.
COMPLETE = (
    "            let wake = {\n"
    "                let mut state = lock(&self.state);\n"
    + PUBLISH + "\n"
    "            };\n"
    "            self.ready.notify_one();\n"
    "            if let Some(waker) = wake {\n"
    "                waker.wake();\n"
    "            }"
)

def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def extract(source: str) -> tuple[str, str]:
    if source.count(COMPLETE) != 1:
        raise ValueError("unsupported complete critical-section shape")
    if source.count("if let Some(result) = " + CONSUME + " {") != 2:
        raise ValueError("unsupported wait/poll take shape")
    if source.count(PUBLISH) != 1 or source.count(CONSUME) != 2:
        raise ValueError("ambiguous field fragments")
    return PUBLISH, CONSUME

def overlay(template: str, publish: str, consume: str) -> str:
    if template.count("@PUBLISH_FRAGMENT@") != 1 or template.count("@CONSUME_FRAGMENT@") != 1:
        raise ValueError("unexpected overlay shape")
    code = template.replace("@PUBLISH_FRAGMENT@", publish).replace("@CONSUME_FRAGMENT@", consume)
    if code.count(publish) != 1 or code.count("    " + consume + "\n}") != 1:
        raise ValueError("actual field fragments not preserved")
    return code

def verify(verus: Path, wrapper: Path, log_path: Path, case: str, timeout: int) -> dict:
    proc = subprocess.run([str(verus), "--crate-type", "lib", "--num-threads", "1",
                           "--no-cheating", "--multiple-errors", "10", str(wrapper)],
                          cwd=wrapper.parent, capture_output=True, text=True,
                          timeout=timeout, check=False)
    log = proc.stdout + proc.stderr
    log_path.write_text(log)
    result = re.findall(r"verification results:: (\d+) verified, (\d+) errors", log)
    if len(result) != 1:
        raise RuntimeError("no unique verifier result")
    verified, errors = map(int, result[0])
    diagnostics = [line for line in log.splitlines() if line.startswith("error:")]
    if case == "positive":
        if (proc.returncode, verified, errors) != (0, 155, 0) or diagnostics:
            raise RuntimeError("actual Reply projection positive proof failed")
    else:
        expected = ("ensures value == old(state).result" if case == "wrong_consume"
                    else "ensures final(state).result == Some(value)")
        if ((proc.returncode, verified, errors) != (1, 154, 1)
                or diagnostics.count("error: postcondition not satisfied") != 1
                or expected not in log
                or any(not d.startswith(("error: postcondition not satisfied", "error: aborting due to"))
                       for d in diagnostics)):
            raise RuntimeError("mutation did not fail exactly intended projection postcondition")
    return {"exit": proc.returncode, "verified": verified, "errors": errors,
            "overlay_sha256": digest((wrapper.parent / "worker_reply.rs").read_bytes()),
            "log_sha256": digest(log.encode())}

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verus", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--igata-root", type=Path, default=HERE.parent.parent)
    parser.add_argument("--upstream-source", type=Path)
    parser.add_argument("--prepare-script", type=Path, default=HERE / "prepare.py")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    verus, out, igata = args.verus.resolve(), args.out.resolve(), args.igata_root.resolve()
    pin = source_pin(igata)
    pub, consume = extract((igata / "src/worker.in").read_text())
    model = (HERE / "worker_protocol.rs").read_bytes()
    model_receipt = json.loads((HERE / "worker_initial_evidence.json").read_text())
    if digest(model) != model_receipt["worker_model_sha256"]:
        raise RuntimeError("worker model changed: verify the mapping against new receipt")
    template = (HERE / "worker_reply_template.rs").read_text()
    out.mkdir(parents=True, exist_ok=False)
    upstream = out / "upstream"
    cmd = ["python3", "-B", str(args.prepare_script.resolve(strict=True)),
           "--verus", str(verus), "--output", str(upstream), "--timeout", str(args.timeout)]
    if args.upstream_source:
        cmd.extend(["--source", str(args.upstream_source.resolve())])
    prep = subprocess.run(cmd, text=True, capture_output=True, check=False, timeout=args.timeout+60)
    (out / "prepare.log").write_text(prep.stdout + prep.stderr)
    if prep.returncode != 0:
        raise RuntimeError("failed to verify official library")
    upstream_evidence = json.loads((upstream / "upstream_evidence.json").read_text())
    if upstream_evidence["verified"] != 145 or upstream_evidence["errors"] != 0:
        raise RuntimeError("unexpected official upstream proof count")
    src = upstream / "src"
    (src / "worker_protocol.rs").write_bytes(model)
    wrapper = src / "igata_worker_reply.rs"
    wrapper.write_bytes((src / "lib.rs").read_bytes() + b"\npub mod worker_protocol;\npub mod worker_reply;\n")
    variants = {
        "positive": (pub, consume),
        "wrong_publication": (pub.replace("Some(value)", "None"), consume),
        "wrong_capture": (pub.replace("state.waker.take()", "state.waker"), consume),
        "wrong_consume": (pub, "state.result"),
    }
    result = {"status": "verified_projected_reply_fragments", "igata_source_pin": pin,
              "upstream": upstream_evidence, "worker_model_sha256": digest(model),
              "template_sha256": digest(template.encode()), "publish_sha256": digest(pub.encode()),
              "consume_sha256": digest(consume.encode()), "cases": {}}
    for name, (publication, consumption) in variants.items():
        (src / "worker_reply.rs").write_text(overlay(template, publication, consumption))
        result["cases"][name] = verify(verus, wrapper, out / (name + ".log"), name, args.timeout)
        print(name, result["cases"][name], flush=True)
    for name, expected in upstream_evidence["sources"].items():
        if digest((upstream / name).read_bytes()) != expected["sha256"]:
            raise RuntimeError("official source changed")
    (out / "worker_reply_evidence.json").write_text(json.dumps(result, indent=2) + "\n")

if __name__ == "__main__":
    main()
