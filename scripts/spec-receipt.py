#!/usr/bin/env python3
"""Strict receipt of the pinned full official Wasm specification run."""
import argparse
import hashlib
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
ROW = re.compile(r'^([A-Za-z0-9_./-]+): (\d+) invocations, (\d+) negative cases, (\d+) unsupported directives$')
TOTAL = re.compile(r'^Passed (\d+) scripts, (\d+) invocations and (\d+) negative cases$')
MINIMUM = (330, 60160, 6397)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def parse(log, log_exit, names):
    if log_exit != 0:
        raise ValueError('spec.sh failed')
    if len(names) != MINIMUM[0] or len(set(names)) != len(names):
        raise ValueError('unexpected pinned manifest size or duplicate')
    rows, totals = {}, []
    for line in log.splitlines():
        if m := ROW.fullmatch(line):
            name = m.group(1)
            if name in rows or name not in names:
                raise ValueError('unexpected or duplicate per-script result')
            rows[name] = dict(zip(('invocations', 'negative', 'unsupported'),
                                  map(int, m.groups()[1:])))
        if m := TOTAL.fullmatch(line):
            totals.append(tuple(map(int, m.groups())))
    if set(rows) != set(names) or len(totals) != 1:
        raise ValueError('missing exact manifest coverage or aggregate')
    if any(row['unsupported'] for row in rows.values()):
        raise ValueError('unsupported directives')
    actual = (len(rows), sum(row['invocations'] for row in rows.values()),
              sum(row['negative'] for row in rows.values()))
    if actual != totals[0] or any(a < m for a, m in zip(actual, MINIMUM)):
        raise ValueError('aggregate mismatch or coverage below pinned minimum')
    if not re.search(r'^test result: ok\. 1 passed; 0 failed;', log, re.M):
        raise ValueError('missing successful actual Rust integration harness')
    return {'scripts': actual[0], 'invocations': actual[1], 'negative': actual[2],
            'unsupported': 0, 'per_script': rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--log', type=Path, required=True)
    parser.add_argument('--exit', type=int, required=True, dest='log_exit')
    parser.add_argument('--revision', required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    manifest = ROOT / 'tests/fixtures/spec-files.txt'
    evidence = {'status': 'unverified', 'revision': args.revision,
                'manifest_sha256': sha(manifest), 'runner_sha256': sha(ROOT/'scripts/spec.sh'),
                'harness_sha256': sha(ROOT/'tests/spec.rs'),
                'log_sha256': sha(args.log), 'exit': args.log_exit,
                'minima': list(MINIMUM)}
    try:
        evidence.update(parse(args.log.read_text(), args.log_exit, manifest.read_text().splitlines()),
                        status='verified_full_pinned_spec')
    except ValueError as error:
        evidence['reason'] = str(error)
    args.output.write_text(json.dumps(evidence, indent=2) + '\n')
    print(json.dumps({k: v for k, v in evidence.items() if k != 'per_script'}))
    return int(evidence['status'] != 'verified_full_pinned_spec')


if __name__ == '__main__':
    raise SystemExit(main())
