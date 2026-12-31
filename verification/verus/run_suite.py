#!/usr/bin/env python3
"""Re-run independent Wasm specifications and actual artifact proof cuts.

Each case writes a distinct receipt. Expected false postconditions must
fail at their exact negative source locations; a timeout, unknown runner,
compile error or absent ordinary consumer is never accepted as success.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
VERIFICATION = ROOT / 'verification'
VERSION = '0.2026.12.27.fb52791'
MIN_SOURCE_OBLIGATIONS = 116
MIN_NEGATIVE_OBLIGATIONS = 44
# Artifact procedures deliberately register their normal consumer.
# A new verify_*.py runner must be registered, not silently skipped.
ARTIFACTS = {
    'verify_chain.py': ('chain', 'compiler', 'check_ordinary_chain.py', []),
    'verify_i32.py': ('i32', 'compiler', 'check_ordinary_i32.py', []),
    'verify_control.py': ('control', 'compiler', 'check_ordinary_control.py', ['--case', 'branch']),
    'verify_countdown.py': ('countdown', 'compiler', 'check_ordinary_control.py', ['--case', 'countdown']),
    'verify_global.py': ('global', 'compiler', 'check_ordinary_control.py', ['--case', 'global']),
    'verify_optimizer_selector.py': ('selector', 'predicate', None, []),
    'verify_optimizer_comparison.py': ('comparison', 'predicate', None, []),
    'verify_memory_helpers.py': ('memory-helpers', 'compiler', 'check_ordinary_memory_helpers.py', []),
}
SUMMARY = re.compile(r'verification results:: (\d+) verified, (\d+) errors')
ERROR = re.compile(r'(?m)^error: ([^\n]+)')
PROOF_FN = re.compile(r'\bproof fn\s+([A-Za-z_]\w*)\s*\(')
LOCATION = re.compile(r'(?m)^\s*--> (.+?):(\d+):(\d+)\s*$')


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def write_json(path: Path, obj: object) -> None:
    path.write_text(json.dumps(obj, indent=2) + '\n')


def source_functions(source: str) -> list[tuple[int, str]]:
    return [(source.count('\n', 0, m.start()) + 1, m.group(1)) for m in PROOF_FN.finditer(source)]


def checked_summary(code: int, log: str, target: Path, source: str,
                    negative: bool = False) -> dict:
    matches = SUMMARY.findall(log)
    if len(matches) != 1:
        raise ValueError('expected exactly one Verus result')
    verified, errors = map(int, matches[0])
    diagnostics = list(ERROR.finditer(log))
    if not negative:
        if code != 0 or errors or diagnostics or verified < MIN_SOURCE_OBLIGATIONS:
            raise ValueError('independent source proof too small or failed')
        return {'verified': verified, 'errors': errors, 'exit': code}
    functions = source_functions(source)
    expected = {name for _, name in functions if name.startswith('incorrect_')}
    if not expected or code != 1 or errors != len(expected) or verified < MIN_SOURCE_OBLIGATIONS:
        raise ValueError('expected exact negative proof count and source obligations')
    failed = []
    for i, error in enumerate(diagnostics):
        category = error.group(1)
        if category.startswith('aborting due to '):
            continue
        if category != 'postcondition not satisfied':
            raise ValueError('negative produced an unrelated diagnostic: ' + category)
        block = log[error.end():diagnostics[i+1].start() if i+1 < len(diagnostics) else len(log)]
        loc = LOCATION.search(block)
        if not loc:
            raise ValueError('negative lacks a primary source location')
        path, line, _ = loc.groups()
        location = Path(path)
        # rustc-style diagnostics can print an absolute path or a path
        # relative to this checkout. Never accept a mismatched file name.
        if not location.is_absolute():
            location = ROOT / location
        if location.resolve() != target.resolve():
            raise ValueError('negative failed outside its admitted source file')
        line = int(line)
        containing = [name for start, name in functions if start <= line]
        if not containing or containing[-1] not in expected or 'failed this postcondition' not in block:
            raise ValueError('negative did not fail its intended postcondition')
        failed.append(containing[-1])
    if set(failed) != expected or len(failed) != len(expected):
        raise ValueError('missing, duplicate or unexpected negative obligation')
    return {'verified': verified, 'errors': errors, 'exit': code, 'expected_rejections': sorted(failed)}


def execute(command: list[str], log: Path, timeout: int) -> tuple[int | None, str]:
    try:
        run = subprocess.Popen(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True, errors='replace', start_new_session=(os.name == 'posix'))
        try:
            text, _ = run.communicate(timeout=timeout)
            code = run.returncode
        except subprocess.TimeoutExpired:
            # The explicit bundle may spawn an SMT solver. Terminate only
            # this case's own isolated process group, not the other jobs.
            if os.name == 'posix':
                try:
                    os.killpg(run.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            else:
                run.kill()
            text, _ = run.communicate()
            text += '\nCASE TIMED OUT\n'
            code = None
    except OSError as error:
        text = f'Unable to start case: {error}\n'
        code = None
    log.write_text(text)
    print(f'{log.name}: exit={code} log_sha256={sha(text.encode())}', flush=True)
    return code, text


def proof_suite(args: argparse.Namespace) -> int:
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    version = subprocess.check_output([str(args.verus), '--version'], text=True).strip()
    if f'Version: {VERSION}' not in version or 'Toolchain: 1.100.1-x86_64-unknown-linux-gnu' not in version:
        raise ValueError('unexpected Verus or proof Rust toolchain version')
    receipt = {'scope': 'registered source and actual-artifact obligations only; not a whole compiler proof',
               'verus_version': version,
               'revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
               'compiler_sha256': sha(args.igata_bin.read_bytes()),
               'source': {}, 'artifacts': {}}
    positive = VERIFICATION / 'wasm_semantics.rs'
    negatives = sorted(VERIFICATION.glob('wasm_*_negative.rs'))
    total_negatives = sum(sum(name.startswith('incorrect_') for _, name in source_functions(path.read_text())) for path in negatives)
    if len(negatives) < 10 or total_negatives < MIN_NEGATIVE_OBLIGATIONS:
        raise ValueError('missing registered negative source files or obligations')
    success = True
    # Source files always run, including a failing positive model. Each
    # negative requires the independent positive baseline and exact location.
    for path in [positive, *negatives]:
        data = path.read_bytes()
        source = data.decode()
        is_negative = path != positive
        count = sum(name.startswith('incorrect_') for _, name in source_functions(source))
        log = out / (path.stem + '.log')
        command = [str(args.verus), '--crate-type', 'lib', '--num-threads', '1', '--no-cheating',
                   '--multiple-errors', str(max(10, count)), str(path)]
        code, text = execute(command, log, args.case_timeout)
        record = {'source_sha256': sha(data), 'log_sha256': sha(text.encode()), 'exit': code}
        try:
            record.update(checked_summary(code, text, path, source, is_negative))
            record['status'] = 'expected_rejection' if is_negative else 'pass'
        except ValueError as error:
            record.update(status='fail', reason=str(error)); success = False
        receipt['source'][path.name] = record
        write_json(out / 'proof-suite.json', receipt)
    present = {p.name for p in VERIFICATION.glob('verify_*.py')}
    if present != set(ARTIFACTS):
        receipt['artifact_registration_error'] = {'missing': sorted(set(ARTIFACTS)-present),
                                                 'unregistered': sorted(present-set(ARTIFACTS))}
        success = False
    for script, (case, implementation, _, _) in ARTIFACTS.items():
        target = out / case
        command = [sys.executable, str(VERIFICATION / script), '--verus', str(args.verus)]
        if implementation == 'compiler':
            command += ['--igata-bin', str(args.igata_bin), '--output', str(target)]
        else:
            command += ['--out', str(target)]
        code, text = execute(command, out / (case + '.log'), args.artifact_timeout)
        evidence = target / 'evidence.json'
        ok = code == 0 and evidence.is_file()
        if ok:
            try:
                doc = json.loads(evidence.read_text())
                ok = f'Version: {VERSION}' in doc.get('verifier_version', '')
            except (ValueError, TypeError, AttributeError):
                ok = False
        record = {'status': 'pass' if ok else 'fail', 'exit': code,
                  'log_sha256': sha(text.encode())}
        if evidence.is_file():
            record['evidence_sha256'] = sha(evidence.read_bytes())
        receipt['artifacts'][case] = record
        success &= ok
        write_json(out / 'proof-suite.json', receipt)
    # Upstream TLA verification is a real, distinct solver run. It is not
    # an Igata protocol proof. New application scripts need explicit wiring.
    tla_scripts = {path.name for path in (VERIFICATION / 'tla').glob('*.py')}
    if tla_scripts != {'prepare.py', 'verify_worker.py'}:
        receipt['temporal_registration_error'] = {'scripts': sorted(tla_scripts)}
        success = False
    tla = out / 'tla-upstream'
    code, text = execute([sys.executable, str(VERIFICATION / 'tla/prepare.py'),
                          '--verus', str(args.verus), '--output', str(tla)],
                         out / 'tla-upstream.log', args.artifact_timeout)
    evidence = tla / 'upstream_evidence.json'
    ok = False
    if code == 0 and evidence.is_file():
        try:
            doc = json.loads(evidence.read_text())
            tracked = json.loads((VERIFICATION / 'tla/upstream_initial_evidence.json').read_text())
            ok = (doc.get('sources') == tracked.get('sources')
                  and doc.get('status') == 'verified_upstream_library_only'
                  and doc.get('verified') == 145 and doc.get('errors') == 0
                  and f'Version: {VERSION}' in doc.get('verifier_version', ''))
        except (ValueError, TypeError, AttributeError):
            ok = False
    receipt['temporal_upstream'] = {'status': 'pass' if ok else 'fail', 'exit': code,
                                    'log_sha256': sha(text.encode()),
                                    'scope': 'upstream library only, not Igata protocol proof'}
    if evidence.is_file():
        receipt['temporal_upstream']['evidence_sha256'] = sha(evidence.read_bytes())
    success &= ok
    write_json(out / 'proof-suite.json', receipt)
    # Execute the actual-mapped abstract worker protocol independently of
    # compiler artifacts. Reuse the verified upstream tree without changing
    # its pin. If upstream verification failed, the worker is blocked.
    worker = out / 'tla-worker'
    if ok:
        code, text = execute([sys.executable, str(VERIFICATION / 'tla/verify_worker.py'),
                              '--verus', str(args.verus), '--upstream-source', str(tla),
                              '--out', str(worker)], out / 'tla-worker.log', args.artifact_timeout)
        worker_evidence = worker / 'worker_evidence.json'
        worker_ok = False
        if code == 0 and worker_evidence.is_file():
            try:
                doc = json.loads(worker_evidence.read_text())
                tracked = json.loads((VERIFICATION / 'tla/worker_initial_evidence.json').read_text())
                pos, neg = doc['cases']['positive'], doc['cases']['negative']
                worker_ok = (doc.get('status') == 'verified_abstract_worker_protocol'
                    and doc['upstream']['sources'] == tracked['upstream']['sources']
                    and doc['igata_source_pin']['files'] == tracked['igata_source_pin']['files']
                    and doc['worker_model_sha256'] == tracked['worker_model_sha256']
                    and all(pos[k] == tracked['cases']['positive'][k] for k in ('exit','verified','errors','negative_properties'))
                    and all(neg[k] == tracked['cases']['negative'][k] for k in ('exit','verified','errors','negative_properties'))
                    and pos['exit'] == 0 and pos['errors'] == 0 and neg['exit'] == 1 and neg['errors'] > 0)
            except (ValueError, TypeError, AttributeError, KeyError):
                worker_ok = False
        receipt['temporal_worker'] = {'status': 'pass' if worker_ok else 'fail', 'exit': code,
                                      'log_sha256': sha(text.encode()),
                                      'scope': 'abstract one-pending worker protocol, not native refinement'}
        if worker_evidence.is_file():
            receipt['temporal_worker']['evidence_sha256'] = sha(worker_evidence.read_bytes())
        success &= worker_ok
    else:
        receipt['temporal_worker'] = {'status': 'blocked', 'reason': 'upstream library proof not established'}
        success = False
    receipt['registered_suite_passed'] = success
    write_json(out / 'proof-suite.json', receipt)
    return 0 if success else 1


def ordinary_suite(args: argparse.Namespace) -> int:
    out = args.output.resolve()
    previous = json.loads((out / 'proof-suite.json').read_text())
    receipt = {'scope': 'ordinary Cargo consumer of exact positive emitted artifacts; no new formal proof',
               'cargo_version': subprocess.check_output(['cargo', '--version'], text=True).strip(),
               'proof_suite_sha256': sha((out / 'proof-suite.json').read_bytes()), 'cases': {}}
    success = True
    for _, (case, _, consumer, flags) in ARTIFACTS.items():
        if consumer is None:
            # A proof of an actual compiler predicate does not create a
            # generated runtime artifact. It has no ordinary guest consumer.
            receipt['cases'][case] = {'status': 'not_applicable', 'reason': 'compiler predicate, no emitted guest'}
            continue
        if previous['artifacts'].get(case, {}).get('status') != 'pass':
            receipt['cases'][case] = {'status': 'blocked', 'reason': 'no successful artifact proof receipt'}
            success = False
        else:
            directory = out / case
            code, text = execute([sys.executable, str(VERIFICATION / consumer), str(directory), *flags],
                                 out / (case + '.ordinary.log'), args.artifact_timeout)
            evidence = directory / 'ordinary-evidence.json'
            ok = code == 0 and evidence.is_file()
            receipt['cases'][case] = {'status': 'pass' if ok else 'fail', 'exit': code,
                                     'log_sha256': sha(text.encode())}
            if evidence.is_file():
                receipt['cases'][case]['evidence_sha256'] = sha(evidence.read_bytes())
            success &= ok
        write_json(out / 'ordinary-suite.json', receipt)
    receipt['registered_suite_passed'] = success
    write_json(out / 'ordinary-suite.json', receipt)
    return 0 if success else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--igata-bin', type=Path)
    parser.add_argument('--verus', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--ordinary', action='store_true')
    parser.add_argument('--case-timeout', type=int, default=120)
    parser.add_argument('--artifact-timeout', type=int, default=1800)
    args = parser.parse_args()
    if args.ordinary:
        return ordinary_suite(args)
    if args.igata_bin is None or args.verus is None:
        parser.error('proof mode requires --igata-bin and --verus')
    args.igata_bin = args.igata_bin.resolve(strict=True)
    args.verus = args.verus.resolve(strict=True)
    return proof_suite(args)


if __name__ == '__main__':
    raise SystemExit(main())
