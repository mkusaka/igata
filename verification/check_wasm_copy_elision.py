#!/usr/bin/env python3
"""Check the exact source of the copy-elision branch; not a proof of the version map."""
import hashlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
SOURCE_SHA256='4873a7190574a238b7251d3aafa8381e025957230f289c02f61ebe7770e6e864'
MODEL_SHA256='2ed7fd9cdec92660fa598584b51f7400864e20b0530a875e8bfbb85c2b064076'
BRANCH_SHA256='f9127919f999a3a9c61aba622cfacfd0fff318979da119194e397814783033f9'
def check(root):
    src=(root/'src/fold.rs').read_bytes();model=(root/'verification/wasm_semantics.rs').read_bytes()
    digest=lambda b:hashlib.sha256(b).hexdigest()
    sigs={ 'optimizer_source':digest(src), 'copies_lines_14_to_76':digest(b''.join(src.splitlines(keepends=True)[13:76])), 'model':digest(model)}
    if list(sigs.values())!=[SOURCE_SHA256,BRANCH_SHA256,MODEL_SHA256]:raise ValueError('unrecognized optimizer or independent semantics revision')
    return sigs
if __name__=='__main__':print(check(ROOT))
