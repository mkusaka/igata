#!/usr/bin/env python3
"""Validate historical emitted span, its pure ghost contract overlay and three exact mutations."""
import argparse
from pathlib import Path

from check_w03_debit import check as check_historical, extract, need, replace_once, sha
HERE = Path(__file__).resolve().parent
SHA = '610540b16ef9e8d9a6bbd9865cecf77c2a016a0197f93cd51ab2e0974b54d03b'
CHECK_DEP = 'e119136097fb1b6e6d0d38c6b181db811a4d37a8cca9409a32fb4dbbc558cb96'
ROWS = {
    'span': ('src/lib.rs', 36627, 36849, SHA),
    'result': ('src/lib.rs', 32815, 32844, '25712188e2e161f7992428faaae9cda641c53b93d94ed775f76a3cd8412ea276'),
    'oob': ('src/lib.rs', 32886, 32929, 'f7677d4d40fda73c1b176e952f45cba08e6501ede4baec81bb67520387f7b4ab'),
}
CONTRACT = b')\n    requires a>0,\n    ensures span_outcome(memory,p,n,a,r),\n'
MUTATIONS = [
    ('incorrect_unaligned_accepted', b'!p.is_multiple_of(a)', b'false'),
    ('incorrect_exact_end_rejected', b'end > memory', b'end >= memory'),
    ('incorrect_wrap_instead_of_trap', b'p.checked_add(n).ok_or(OOB)?', b'p.wrapping_add(n)'),
]

def check(guest, receipt):
    need(sha((HERE / 'check_w03_debit.py').read_bytes()) == CHECK_DEP, 'historical checker identity')
    check_historical(guest, receipt)
    pos = (HERE / 'w03_span.rs').read_bytes()
    neg = (HERE / 'w03_span_negative.rs').read_bytes()
    need(pos.count(b'#[path="w03_debit.rs"]\npub mod historical;\nuse historical::Trap;') == 1,
         'historical emitted trap dependency changed')
    f = extract(pos, 'span')
    raw = replace_once(replace_once(f, b'(r: ', b''), CONTRACT, b'')
    need(sha(raw) == SHA, 'positive executable erasure differs')
    deps = {'span': raw}
    for k, prefix in [('result', b'type R<T> = '), ('oob', b'const OOB: ')]:
        need(pos.count(prefix) == 1, 'duplicate declaration')
        i = pos.index(prefix)
        decl = pos[i:pos.index(b';\n', i) + 2]
        need(sha(decl) == ROWS[k][3] and neg.count(decl) == 1, 'support identity '+k)
        deps[k] = decl
    for name, old, new in MUTATIONS:
        mut = replace_once(extract(neg, name), b'fn '+name.encode()+b'(', b'fn span(')
        need(mut == replace_once(f, old, new), 'non-allowlisted mutant difference: '+name)
    if guest is not None:
        for k, (file, start, end, _) in ROWS.items():
            data = (Path(guest) / file).read_bytes()
            need(data[start:end] == deps[k] and data.count(deps[k]) == 1, 'actual emitted range: '+k)
    return 'historical tree, trap, span, aliases and mutants match' if guest else 'recorded span and mutant bytes match (actual guest not supplied)'

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--guest', type=Path)
    parser.add_argument('--receipt', type=Path)
    args = parser.parse_args()
    print(check(args.guest, args.receipt))
