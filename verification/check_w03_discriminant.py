#!/usr/bin/env python3
"""Offline provenance/erasure check for the historical generated discriminant fragment."""
import argparse
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ORIGIN = json.loads((HERE / 'w03_discriminant_origin.json').read_text())

def digest(data):
    return hashlib.sha256(data).hexdigest()

def need(value, detail):
    if not value:
        raise ValueError(detail)

def function(source, name):
    prefix = b'fn ' + name.encode() + b'('
    need(source.count(prefix) == 1, 'missing or duplicate function: ' + name)
    start = source.index(prefix)
    end = source.index(b'\n}\n', start) + 3
    return source[start:end]

def erased(source):
    prefix = b'(w: '
    suffix = b')\n    ensures variant_count_width(n,w),\n'
    need(source.count(prefix) == source.count(suffix) == 1, 'ghost insertion count')
    return source.replace(prefix, b'', 1).replace(suffix, b'', 1)

def check(guest=None, receipt_path=None):
    m = ORIGIN['actual_emitted_manifest']
    extras = ORIGIN['separately_pinned_consumer_inputs']
    receipt = (receipt_path or (HERE.parent / ORIGIN['receipt_path'])).read_bytes()
    need(digest(receipt) == ORIGIN['receipt_sha256'], 'historical receipt changed')
    record = json.loads(receipt)
    need(m == record['original_generated_files'], 'origin manifest differs')
    need(extras == {'Cargo.lock': record['cargo_lock_sha256'],
                    'src/main.rs': record['downstream_driver_sha256']}, 'ordinary driver/lock differs')
    need(digest(json.dumps(m, sort_keys=True, separators=(',', ':')).encode()) ==
         ORIGIN['manifest_sha256'], 'manifest digest')
    meta = ORIGIN['fragment']
    raw = (HERE / 'w03_discriminant_actual.rs.txt').read_bytes()
    need(digest(raw) == meta['sha256'], 'recorded fragment digest')
    original = function((HERE / 'w03_discriminant.rs').read_bytes(), 'discriminant')
    need(erased(original) == raw, 'ghost erasure changed emitted bytes')
    body = original[original.index(b'{\n'):]
    need(body == raw[raw.index(b'{\n'):] and digest(body) == meta['body_sha256'], 'executable body drift')
    neg = (HERE / 'w03_discriminant_negative.rs').read_bytes()
    for row in ORIGIN['mutants']:
        name = row['name']
        mutant = function(neg, name).replace(b'fn ' + name.encode() + b'(', b'fn discriminant(', 1)
        before, after = row['old'].encode(), row['new'].encode()
        need(original.count(before) == 1 and mutant == original.replace(before, after, 1),
             'mutant, contract or source differs: ' + name)
    if guest is not None:
        entries = list(guest.rglob('*'))
        need(not any(x.is_symlink() for x in entries), 'symlink in retained output')
        files = {x.relative_to(guest).as_posix(): digest(x.read_bytes()) for x in entries if x.is_file()}
        need(files == {**m, **extras}, 'actual emitted tree/ordinary input mismatch')
        source = (guest / meta['file']).read_bytes()
        need(source[meta['start']:meta['end_exclusive']] == raw and source.count(raw) == 1,
             'actual emitted byte range differs')
    return 'pinned historical emitted tree + fragment checked' if guest is not None else 'recorded bytes and ghost/negative overlays checked (actual tree not supplied)'

if __name__ == '__main__':
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--guest', type=Path, help='the exact retained historical split-0 output including the separately pinned driver and Cargo.lock')
    ap.add_argument('--receipt', type=Path, help='alternate location of the exact historical public receipt; SHA-256 is still required')
    args = ap.parse_args()
    print(check(args.guest, args.receipt))
