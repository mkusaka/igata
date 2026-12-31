"""An intentional wrong-arity generated-source copy must fail the real oracle."""
import argparse,subprocess,re
from pathlib import Path
p=argparse.ArgumentParser()
p.add_argument('--manifest',type=Path,required=True)
p.add_argument('--target',type=Path,required=True)
a=p.parse_args()
r=subprocess.run(['cargo','run','--locked','--offline','--quiet','-j1','--manifest-path',a.manifest,'--target-dir',a.target],capture_output=True,timeout=180)
print(r.stdout.decode(errors='replace'))
s=r.stderr.decode(errors='replace');print(s)
assert r.returncode==101 and 'wide_signature_identity' in s and 'left: Err(IndirectCallTypeMismatch)' in s and 'right: Ok(1179648)' in s and re.search(r'panicked at (?:[^\n]*[/\\])?src[/\\]main\.rs:\d+:\d+:',s) is not None and 'could not compile' not in s
print('IGATA_WIDE_ARITY_MUTANT_REJECTED exact IndirectCallTypeMismatch versus Ok(1179648)')
