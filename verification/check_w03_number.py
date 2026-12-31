#!/usr/bin/env python3
"""Verify historical nested load::number byte identity; never substitute an implementation."""
import argparse
from pathlib import Path
from check_w03_debit import check as historical, sha, need, replace_once
HERE=Path(__file__).resolve().parent
FILE='src/lib.rs'
START,END=36922,37072
RAW_SHA='b16f3796a193bc0070049d3d8fcffa2f3dca77232943e98dbc0e5ed142b4fde8'
SUFFIX=b')\n        requires bytes@.len()<=8,\n        ensures r==value(bytes@),\n'
MUTANTS=[
    ('incorrect_nonzero_padding',b'let mut x = [0; 8];',b'let mut x = [1; 8];'),
    ('incorrect_big_endian_result',b'u64::from_le_bytes(x)',b'u64::from_le_bytes([x[7],x[6],x[5],x[4],x[3],x[2],x[1],x[0]])'),
    ('incorrect_full_width_not_copied',b'x[..bytes.len()].copy_from_slice(bytes);',b'if bytes.len() < 8 { x[..bytes.len()].copy_from_slice(bytes); }'),
]

def fn(data,name):
    prefix=b'    fn '+name.encode()+b'('
    need(data.count(prefix)==1,'expected single nested function: '+name)
    i=data.index(prefix)
    return data[i:data.index(b'\n    }\n',i)+7]

def check(guest,receipt):
    historical(guest,receipt)
    pos=(HERE/'w03_number.rs').read_bytes();neg=(HERE/'w03_number_negative.rs').read_bytes()
    f=fn(pos,'number')
    raw=replace_once(replace_once(replace_once(f,b'(r: ',b''),SUFFIX,b''),b'        proof { conversion_bridge(x@); }\n',b'')
    need(sha(raw)==RAW_SHA,'ghost erasure differs from historical nested helper')
    for name,a,b in MUTANTS:
        m=replace_once(fn(neg,name),b'fn '+name.encode()+b'(',b'fn number(')
        need(m==replace_once(f,a,b),'unexpected executable/contract change: '+name)
    if guest:
        data=(guest/FILE).read_bytes()
        need(data[START:END]==raw and data.count(raw)==1,'emitted byte interval differs')
    return 'historical guest/interval/annotation/three mutation identities checked' if guest else 'recorded historical helper, contract erasure and mutation identities checked'
if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--guest',type=Path);ap.add_argument('--receipt',type=Path)
    a=ap.parse_args();print(check(a.guest,a.receipt))
