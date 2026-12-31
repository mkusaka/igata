#!/usr/bin/env python3
"""Inventory only: enumerate historical number/load calls, not a proof of native callers."""
import argparse
import hashlib
import re
from pathlib import Path
import check_w03_number as profile

LIB = '943253157cbff5f8e8e0bf84568079f8132f766413b5d19105ec4afe0e3d7e84'
NUMBER = (1083,1091,1092,1094)
LOAD = (1078,1087,1316,1768,2031,4527,5692,6142)
def call_lines(lines, name):
    # Purposefully sufficient only for these exact pinned bytes, not a Rust parser.
    needle=re.compile(rb'\b'+name+rb'\s*\(')
    decl=re.compile(rb'^\s*fn\s+'+name+rb'\s*\(')
    return tuple(i for i,line in enumerate(lines,1) for _ in needle.finditer(line) if not decl.match(line))
def check(guest,receipt):
    profile.check(guest,receipt)
    src=(guest/'src/lib.rs').read_bytes()
    if hashlib.sha256(src).hexdigest()!=LIB: raise ValueError('unknown emitted library')
    rows=src.splitlines(keepends=True)
    if call_lines(rows,b'number')!=NUMBER or call_lines(rows,b'load')!=LOAD: raise ValueError('unexpected call inventory')
    if set(re.findall(rb'\bword:(\d+),',b''.join(rows[7357:7359])))!={b'4'}: raise ValueError('unexpected observed width in static signatures')
    return {'number_call_lines':NUMBER,'load_call_lines':LOAD,'word_widths_in_static_sig_tables':[4]}
if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('guest',type=Path);parser.add_argument('--receipt',type=Path)
    a=parser.parse_args();print(check(a.guest,a.receipt))
