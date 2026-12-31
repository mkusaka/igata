#!/usr/bin/env python3
"""Actual generated Rust witness; only exact semantic negative accepted."""
import argparse,hashlib,json,subprocess
from pathlib import Path
def main():
    p=argparse.ArgumentParser()
    p.add_argument('--mode',choices=['positive','negative'],required=True)
    p.add_argument('--binary',type=Path,required=True)
    p.add_argument('--fixture',type=Path,required=True)
    p.add_argument('--out',type=Path,required=True)
    a=p.parse_args()
    def invoke(name):
        v=subprocess.run([a.binary,'run',a.fixture,name],capture_output=True,timeout=90)
        return v
    rows=[]
    if a.mode=='positive':
        for name,wanted in [('nullable_default',b'[1]\n'),('scalar_default',b'[0]\n')]:
            v=invoke(name); assert v.returncode==0 and v.stdout==wanted
            rows.append({'export':name,'exit':0,'stdout':v.stdout.decode().strip(),'oracle_matches':True})
        for name,wanted in [('nullable_trap',b'UninitializedElement'),('first_unreachable',b'Unreachable')]:
            v=invoke(name);assert v.returncode!=0 and not v.stdout and wanted in v.stderr
            rows.append({'export':name,'exit':v.returncode,'stdout_empty':True,'trap':wanted.decode(),'oracle_matches':True})
        result={'mode':a.mode,'positive_pass':True,'rows':rows}
    else:
        v=invoke('nullable_default')
        # The mutant must BUILD AND RUN, produce exactly the specified
        # incorrect guest value, and fail the identical positive oracle.
        assert v.returncode==0 and v.stdout==b'[0]\n'
        try:assert v.stdout==b'[1]\n'
        except AssertionError:rejected=True
        else:rejected=False
        assert rejected
        result={'mode':a.mode,'export':'nullable_default','exit':0,'expected':'[1]','actual':'[0]','positive_oracle_rejected':True,'wrong_value_witness':True}
    result['binary_sha256']=hashlib.sha256(a.binary.read_bytes()).hexdigest()
    result['fixture_sha256']=hashlib.sha256(a.fixture.read_bytes()).hexdigest()
    with a.out.open('x') as f:print(json.dumps(result,sort_keys=True,indent=2),file=f)
    print('IGATA_EARLY_DROP_WITNESS '+json.dumps(result,sort_keys=True,separators=(',',':')),flush=True)
if __name__=='__main__':main()
