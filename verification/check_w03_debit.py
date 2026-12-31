#!/usr/bin/env python3
"""Offline byte provenance, erasure and exact executable mutants for one emitted debit."""
import argparse
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ORIGIN = 'w03_discriminant_origin.json'
ORIGIN_SHA = '78cc69332219a52e561e3eb8e4fe74cc29798f3b30c0161145799deeb81ad40f'
ROWS = {
    'trap': ('src/runtime.rs', 140, 783, 'a82d8ffee03fab35846a6fb8b1b8a69019973a1b85edc1f5fa2ae247d793b8bd'),
    'result': ('src/lib.rs', 32815, 32844, '25712188e2e161f7992428faaae9cda641c53b93d94ed775f76a3cd8412ea276'),
    'limit': ('src/lib.rs', 32929, 32978, '46d1d54ea22100c0cc04a4c824172f2fe6764be743be1d29faf010d7c09bd35c'),
    'debit': ('src/lib.rs', 39142, 39262, '735a3fe449552abdf1b38d5dc793db71879a701943e47da56a86d11a7a24c959'),
}
BINDER = b'(r: '
CONTRACT = b')\n    ensures debit_outcome(*old(budget),cost,*final(budget),r),\n'
MUTATIONS = [
    ('incorrect_free_debit', b'checked_sub(cost)', b'checked_sub(0)'),
    ('incorrect_error_kind', b'.ok_or(LIMIT)', b'.ok_or(Trap::IntegerOverflow)'),
    ('incorrect_error_writes_zero', b'    *budget = budget.checked_sub', b'    if cost > *budget { *budget = 0; }\n    *budget = budget.checked_sub'),
]

def sha(b):
    return hashlib.sha256(b).hexdigest()

def need(ok, msg):
    if not ok:
        raise ValueError(msg)

def extract(source, name):
    start = b'fn ' + name.encode() + b'('
    need(source.count(start) == 1, 'expected one function: ' + name)
    i = source.index(start)
    return source[i:source.index(b'\n}\n', i) + 3]

def replace_once(b, old, new):
    need(b.count(old) == 1, 'expected one exact replacement site')
    return b.replace(old, new, 1)

def check(guest, receipt):
    origin_bytes = (HERE / ORIGIN).read_bytes()
    need(sha(origin_bytes) == ORIGIN_SHA, 'pinned historical origin changed')
    origin = json.loads(origin_bytes)
    raw_record = Path(receipt or (HERE.parent / origin['receipt_path'])).read_bytes()
    need(sha(raw_record) == origin['receipt_sha256'], 'pinned historical build receipt changed')
    rec = json.loads(raw_record)
    manifest = rec['original_generated_files']
    need(manifest == origin['actual_emitted_manifest'], 'different emitted guest')
    extras = {'Cargo.lock': rec['cargo_lock_sha256'], 'src/main.rs': rec['downstream_driver_sha256']}
    need(extras == origin['separately_pinned_consumer_inputs'], 'historical consumer inputs changed')
    positive = (HERE / 'w03_debit.rs').read_bytes()
    negative = (HERE / 'w03_debit_negative.rs').read_bytes()
    fn = extract(positive, 'debit')
    erased = replace_once(replace_once(fn, BINDER, b''), CONTRACT, b'')
    need(sha(erased) == ROWS['debit'][3], 'ghost erasure no longer matches historical function')
    deps = {}
    trap_start = b'#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Trap {'
    trap_end = positive.index(b'\n}\n', positive.index(trap_start)) + 3
    deps['trap'] = positive[positive.index(trap_start):trap_end]
    for k, sig in [('result', b'type R<T> = '), ('limit', b'const LIMIT: ')]:
        need(positive.count(sig) == 1, 'duplicate alias or limit')
        i = positive.index(sig)
        deps[k] = positive[i:positive.index(b';\n', i) + 2]
    for k, raw in deps.items():
        need(sha(raw) == ROWS[k][3], 'support bytes changed: ' + k)
    need(negative.count(deps['result']) == negative.count(deps['limit']) == 1, 'negative aliases differ')
    for name, old, new in MUTATIONS:
        actual = replace_once(extract(negative, name), b'fn '+name.encode()+b'(', b'fn debit(')
        need(actual == replace_once(fn, old, new), 'mutant body or contract changed: '+name)
    if guest is not None:
        root = Path(guest)
        entries = list(root.rglob('*'))
        need(not root.is_symlink() and all(not q.is_symlink() for q in entries), 'symlink in guest')
        got = {q.relative_to(root).as_posix(): sha(q.read_bytes()) for q in entries if q.is_file()}
        need(got == {**manifest, **extras}, 'actual tree differs from exact historical inventory')
        for k, (path, start, end, digest) in ROWS.items():
            b = (root / path).read_bytes()
            raw = erased if k == 'debit' else deps[k]
            need(b[start:end] == raw and b.count(raw) == 1 and sha(raw) == digest, 'actual range differs: '+k)
    return 'complete historical emitted tree and all four byte ranges matched' if guest else 'recorded erasure, support declarations and exact executable mutations matched; no guest supplied'

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--guest', type=Path)
    parser.add_argument('--receipt', type=Path)
    args = parser.parse_args()
    print(check(args.guest, args.receipt))
