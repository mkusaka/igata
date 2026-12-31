#!/usr/bin/env python3
"""Exercise the census checker's rejection rules without executing Igata or Verus."""
import argparse,copy,json
from pathlib import Path
import check_verus_capability_inventory as c
def controls(d,root):
    stop=[]
    def bad(name,edit,expected):
        v=copy.deepcopy(d);edit(v)
        try:c.structural(v)
        except ValueError as exc:
            if str(exc)!=expected:raise
            stop.append(name);return
        raise AssertionError('accepted: '+name)
    bad('wrong tool pin',lambda v:v['upstream'].update(revision='old'),'toolchain pin')
    bad('wrong source tree',lambda v:v.update(igata_reference_tree='old'),'tree pin')
    bad('wrong reference commit',lambda v:v.update(igata_reference='old'),'reference commit')
    bad('count drift',lambda v:v['counts'].update(P=24),'declared counts')
    bad('lost guide row',lambda v:v['guide'].pop(),'guide coverage')
    bad('repeated guide position',lambda v:v['guide'][1].__setitem__(0,v['guide'][0][0]),'source line order or duplicate')
    bad('lost Rust row',lambda v:v['matrix'].pop(),'matrix coverage')
    bad('repeated Rust ID',lambda v:v['matrix'][1].__setitem__(1,v['matrix'][0][1]),'feature identifiers')
    bad('unknown evidence',lambda v:v['profiles']['A'].__setitem__(2,'not-a-receipt'),'profile evidence reference')
    bad('observation with no receipt',lambda v:v['profiles']['C'].__setitem__(2,'-'),'unanchored observed use')
    bad('unsupported called verified',lambda v:next(x for x in v['matrix'] if x[2]=='U').__setitem__(3,'A'),'unavailable labelled as use')
    bad('vstd called verified',lambda v:next(x for x in v['matrix'] if x[2]=='V').__setitem__(3,'A'),'vstd alternative mislabelled')
    bad('real syntax blocker erased',lambda v:v['profiles']['H'].__setitem__(0,'observed'),'actual unsupported mislabelled')
    bad('placeholder counted',lambda v:v['profiles']['PH'].__setitem__(0,'index-only'),'outline status')
    for name,edit,etype in [('stale source digest',lambda v:v['evidence']['a'].__setitem__(1,'0'*64),ValueError),('missing receipt',lambda v:v['evidence']['a'].__setitem__(2,'verification/nonexistent-f06-archive.json'),FileNotFoundError)]:
        v=copy.deepcopy(d);edit(v)
        try:c.evidence(v,root)
        except etype:stop.append(name);continue
        raise AssertionError('accepted: '+name)
    return stop
def main():
    p=argparse.ArgumentParser();p.add_argument('--repo',required=True,type=Path);p.add_argument('--inventory',type=Path);a=p.parse_args()
    f=a.inventory or a.repo/'docs/verification-evidence/verus-capability-inventory.json';d=json.loads(f.read_bytes());c.structural(d);c.evidence(d,a.repo);failed=controls(d,a.repo)
    print(json.dumps({'status':'synthetic_rejections_not_new_proofs','accepted_baseline':True,'rejected':failed,'new_solver_runs':0},sort_keys=True))
if __name__=='__main__':main()
