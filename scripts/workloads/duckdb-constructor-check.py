#!/usr/bin/env python3
"""Separate compile/link from executing the generated constructor test.

The current normal generated guest is unchanged. Keep compact phase,
resource, Rust diagnostic and test receipts even after a failing stage.
"""
from __future__ import annotations
import argparse
from collections import deque
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import shutil
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parents[2]


def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda: f.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def read_messages(log: Path) -> list[dict]:
    entries = []
    with log.open(errors='replace') as stream:
        for line in stream:
            try:
                item = json.loads(line)
            except json.JSONDecodeError:
                continue
            if isinstance(item, dict) and (item.get('reason') == 'compiler-artifact'
                    or (item.get('reason') == 'compiler-message'
                        and item.get('message', {}).get('level') == 'error')):
                entries.append(item)
    return entries


def test_executable(messages: list[dict], target: Path, name: str) -> Path:
    files = set()
    for item in messages:
        if (item.get('reason') == 'compiler-artifact'
                and item.get('target', {}).get('name') == name
                and 'test' in item.get('target', {}).get('kind', [])
                and isinstance(item.get('executable'), str)):
            executable = Path(item['executable'])
            if not executable.is_file() or executable.is_symlink():
                raise ValueError('missing or linked test executable')
            path = executable.resolve(strict=True)
            if not path.is_relative_to(target.resolve()):
                raise ValueError('test executable outside selected target')
            files.add(path)
    if len(files) != 1:
        raise ValueError(f'expected one test executable, got {len(files)}')
    return files.pop()


def run(command: list[str], cwd: Path, env: dict[str, str], stdout: Path, stderr: Path | None, workspace: Path) -> dict:
    start = time.monotonic()
    before = shutil.disk_usage(workspace).free
    with stdout.open('wb') as log:
        # Cargo JSON and its stderr are separate; the actual test stdout
        # and stderr are captured together to retain a useful panic trace.
        err = stderr.open('wb') if stderr else None
        try:
            proc = subprocess.Popen(command, cwd=cwd, env=env, stdout=log,
                                    stderr=err if err is not None else subprocess.STDOUT)
            while proc.poll() is None:
                try:
                    proc.wait(timeout=30)
                except subprocess.TimeoutExpired:
                    print(f'Stage running: {time.monotonic()-start:.0f}s; '
                          f'workspace free bytes {shutil.disk_usage(workspace).free}', flush=True)
            code = proc.returncode
        finally:
            if err is not None:
                err.close()
    return {'exit': code, 'elapsed_s': round(time.monotonic()-start, 3),
            # Linux ru_maxrss is KiB for the largest child, not aggregate.
            'max_child_rss_kib': resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss,
            'disk_free_before': before, 'disk_free_after': shutil.disk_usage(workspace).free}


def receipt(diagnostics: Path, name: str, data: dict) -> None:
    path = diagnostics / (name + '.json')
    path.write_text(json.dumps(data, indent=2) + '\n')
    print(json.dumps(data, indent=2))
    if summary := os.environ.get('GITHUB_STEP_SUMMARY'):
        with open(summary, 'a') as fp:
            fp.write(f'\n### DuckDB {name} stage\n\n```json\n{json.dumps(data, indent=2)}\n```\n')


def build(args: argparse.Namespace, work: Path, diagnostics: Path) -> int:
    guest = work / 'guest'
    target = work / 'target'
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_BUILD_JOBS='1',
               CARGO_INCREMENTAL='0', CARGO_PROFILE_DEV_DEBUG='0')
    log = diagnostics / 'cargo-build.jsonl'
    stderr = diagnostics / 'cargo-build.stderr.log'
    data = run([os.environ.get('CARGO', 'cargo'), 'test', '--offline', '-j1',
                '--manifest-path', str(guest / 'Cargo.toml'), '--test', args.test_name,
                '--no-run', '--message-format=json'], ROOT, env, log, stderr, work)
    messages = read_messages(log)
    errors = [item['message'].get('rendered') or item['message'].get('message', '')
              for item in messages if item.get('reason') == 'compiler-message'
              and item.get('message', {}).get('level') == 'error']
    data['compiler_error_count'] = len(errors)
    with stderr.open(errors='replace') as stream:
        tail = ''.join(deque(stream, maxlen=60))
    # Keep the original raw files for diagnosis, while the compact
    # artifact and step output are each bounded for reliable retrieval.
    compact = '\n'.join(message[:8000] for message in errors[:16]) + '\n' + tail[-24000:]
    (diagnostics / 'build-errors.log').write_text(compact)
    if data['exit'] == 0:
        try:
            executable = test_executable(messages, target, args.test_name)
            data['test_executable'] = executable.relative_to(work).as_posix()
            data['test_binary_sha256'] = digest(executable)
        except ValueError as error:
            data.update(exit=1, error=str(error))
    if data['exit'] != 0:
        print(compact[-20000:])
    receipt(diagnostics, 'build', data)
    return 0 if data['exit'] == 0 else 1


def successful_test(log: str, name: str, minimum: int) -> bool:
    pattern = r'(?m)^test ' + re.escape(name) + r' \.\.\. ok\s*$'
    result = re.findall(r'(?m)^test result: ok\. (\d+) passed; 0 failed; 0 ignored;', log)
    return bool(re.search(pattern, log) and len(result) == 1 and int(result[0]) >= minimum)


def execute(args: argparse.Namespace, work: Path, diagnostics: Path) -> int:
    previous = json.loads((diagnostics / 'build.json').read_text())
    if previous['exit'] != 0:
        raise RuntimeError('no successful compile/link receipt')
    binary = (work / previous['test_executable']).resolve(strict=True)
    if not binary.is_relative_to((work / 'target').resolve()) or digest(binary) != previous['test_binary_sha256']:
        raise RuntimeError('compiled constructor test binary changed')
    log = diagnostics / 'test.log'
    data = run([str(binary), '--test-threads=1', '--nocapture'], work / 'guest', dict(os.environ), log, None, work)
    result = log.read_text(errors='replace')
    data['test_binary_sha256'] = previous['test_binary_sha256']
    data['required_case'] = args.required_case
    data['required_case_passed'] = successful_test(result, args.required_case, args.min_passed)
    # Do not count a wrong executable, filtered, or absent test as success.
    if data['exit'] == 0 and not data['required_case_passed']:
        data.update(exit=1, error='required constructor test or additional checks were missing')
    print(result[-20000:])
    receipt(diagnostics, 'execute', data)
    return 0 if data['exit'] == 0 else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, required=True)
    parser.add_argument('--stage', choices=['build', 'execute'], required=True)
    parser.add_argument('--test-name', default='duckdb-constructors')
    parser.add_argument('--required-case', default='constructors_match_the_official_worker')
    parser.add_argument('--min-passed', type=int, default=7)
    args = parser.parse_args()
    if not re.fullmatch(r'[\w-]+', args.test_name) or args.min_passed < 1:
        parser.error('invalid test selection')
    work = args.work.resolve(strict=True)
    if not (work / 'guest/Cargo.toml').is_file():
        parser.error('missing prepared generated guest')
    diagnostics = work / 'diagnostics'
    diagnostics.mkdir(exist_ok=True)
    try:
        return (build if args.stage == 'build' else execute)(args, work, diagnostics)
    except (OSError, RuntimeError, ValueError, KeyError) as error:
        receipt(diagnostics, args.stage, {'exit': 1, 'error': str(error)})
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
