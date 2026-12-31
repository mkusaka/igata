#!/usr/bin/env python3
"""Verify the exact emit counter/fallback fragments under explicit flush projection."""
from __future__ import annotations
import argparse, hashlib, json, re, subprocess
from pathlib import Path
import sys
sys.dont_write_bytecode=True
from verify_optimizer_selector import source_pin
HERE=Path(__file__).resolve().parent
SOURCE_SHA="d2b1a1e8f604e897869f0439ea2532ba0b2c8d016ff47567d7a1af1cb11288f4"
PREFIX='''        if self.ops == 16 {
            self.flush(out)?;
        }
        self.ops += 1;'''
FALLBACK='''                self.flush(out)?;
                return Ok(false);'''
FLUSH='''        for (dst, value) in self.pending.drain(..) {
            value.assign(out, dst)?;
        }
        self.ops = 0;
        Ok(())'''
EXPECTED_COUNTER_SITES=['ops: usize,','ops = 0;','ops == 16 {','ops += 1;']
DEFAULT='#[derive(Default)]\npub(super) struct Expressions {\n    pending: Vec<(usize, Value)>,\n    ops: usize,\n}'
def digest(b:bytes)->str:return hashlib.sha256(b).hexdigest()
def extract(data:bytes)->tuple[str,str]:
    if digest(data)!=SOURCE_SHA:
        raise ValueError('whole source changed; exact re-admission required')
    s=data.decode()
    if (s.count(PREFIX+'\n        // The folding pass')!=1 or s.count(PREFIX)!=1
        or s.count('            _ => {\n'+FALLBACK+'\n            }\n        }\n        Ok(true)')!=1
        or s.count(FALLBACK)!=1 or s.count(FLUSH)!=1 or s.count(DEFAULT)!=1
        or re.findall(r'\bops\b[^\n]*',s)!=EXPECTED_COUNTER_SITES):
        raise ValueError('actual counter/default/flush/fallback shape changed or ambiguous')
    return PREFIX,FALLBACK
def generated(template:str,prefix:str,fallback:str)->str:
    if template.count('@ACTUAL_PROLOGUE@')!=1 or template.count('@ACTUAL_FALLBACK@')!=1:
        raise ValueError('missing/ambiguous overlay insertion')
    out=template.replace('@ACTUAL_PROLOGUE@',prefix).replace('@ACTUAL_FALLBACK@',fallback)
    if out.count(prefix)!=1 or out.count(fallback)!=1:
        raise ValueError('actual executable fragment not retained')
    return out
def run_case(verus:Path,target:Path,name:str,timeout:int)->dict:
    command=[str(verus),'--crate-type','lib','--num-threads','1','--no-cheating','--multiple-errors','10',target.name]
    r=subprocess.run(command,cwd=target.parent,capture_output=True,text=True,timeout=timeout)
    log=r.stdout+r.stderr;target.with_suffix('.log').write_text(log)
    counts=re.findall(r'verification results:: (\d+) verified, (\d+) errors',log)
    if len(counts)!=1:raise RuntimeError('no unique verifier summary: '+name)
    verified,errors=map(int,counts[0])
    diagnostics=[line for line in log.splitlines() if line.startswith('error:')]
    expected=None if name=='positive' else ('emit_fallback' if name=='wrong_barrier_result' else 'emit_prologue')
    if expected is None:
        if r.returncode!=0 or (verified,errors)!=(3,0) or diagnostics:
            raise RuntimeError('positive proof failed: '+name)
    else:
        other=[x for x in diagnostics if x!='error: postcondition not satisfied' and not x.startswith('error: aborting due to')]
        intended_count=2 if name=='wrong_threshold' else 1
        if r.returncode!=1 or (verified,errors)!=(2,1) or other or diagnostics.count('error: postcondition not satisfied')!=intended_count:
            raise RuntimeError('not precise intended rejection: '+name)
        blocks=re.findall(r'^error: postcondition not satisfied\n(.*?)(?=^error:|\Z)',log,re.M|re.S)
        if len(blocks)!=intended_count:raise RuntimeError('wrong exact diagnostic block count')
        labels=[(i,n)for i,line in enumerate(target.read_text().splitlines(),1) if (m:=re.match(r'\s*pub fn (\w+)\(',line)) for n in (m.group(1),)]
        spans=[];exits=[]
        for block in blocks:
            loc=re.search(r'--> (?:[^\n]*[/\\])?'+re.escape(target.name)+r':(\d+):\d+',block)
            if loc is None:raise RuntimeError('missing actual source span')
            lineno=int(loc.group(1))
            previous=[x for x in labels if x[0]<=lineno]
            if not previous or max(previous)[1]!=expected:raise RuntimeError('wrong function obligation')
            marker='ensures final(self).ops<=16' if expected=='emit_prologue' else 'ensures final(out).calls==old(out).calls+1'
            if marker not in block:raise RuntimeError('wrong contract marker: '+name)
            spans.append(lineno)
            if 'at the end of the function body' in block:exits.append('end')
            elif 'at this exit' in block:exits.append('return')
            else:raise RuntimeError('unexpected diagnostic exit location')
        if name=='wrong_threshold' and (len(set(spans))!=1 or sorted(exits)!=['end','return']):
            raise RuntimeError('threshold must reject both exact contract exits')
    return {'verification':{'verified':verified,'errors':errors,'exit':r.returncode},'candidate_sha256':digest(target.read_bytes()),
            'log_sha256':digest(log.encode()),'intended_function':expected,'intended_diagnostic_count':0 if expected is None else intended_count,'other_errors':0,'command_options':command[1:-1]}
def main()->None:
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--source',type=Path,default=HERE.parent/'src/lower/expressions.rs')
    p.add_argument('--verus',type=Path,required=True)
    p.add_argument('--out',type=Path,required=True)
    p.add_argument('--timeout',type=int,default=30)
    a=p.parse_args();source=a.source.resolve();out=a.out.resolve();verus=a.verus.resolve()
    data=source.read_bytes();prefix,fallback=extract(data)
    template=(HERE/'optimizer_emit_threshold.rs.in').read_text()
    variants={'positive':(prefix,fallback),'wrong_threshold':(prefix.replace('== 16','== 15',1),fallback),
              'wrong_increment':(prefix.replace('+= 1','+= 2',1),fallback),
              'wrong_barrier_result':(prefix,fallback.replace('Ok(false)','Ok(true)',1))}
    receipt={'status':'verified_actual_projected_emit_counter_and_fallback','source_pin':source_pin(source,data),
             'source_sha256':digest(data),'template_sha256':digest(template.encode()),'prologue_sha256':digest(prefix.encode()),
             'fallback_sha256':digest(fallback.encode()),'flush_source_body_sha256':digest(FLUSH.encode()),
             'counter_source_sites':EXPECTED_COUNTER_SITES,'default_shape_sha256':digest(DEFAULT.encode()),
             'scope':'Exact active emit prologue/fallback statements under an executable projected flush-result contract; native Vec drain, Value::assign, String/emitter/caller validation and actual pending bound remain unproved.',
             'verus_version':subprocess.check_output([str(verus),'--version'],text=True).strip(),'cases':{}}
    out.mkdir(parents=True,exist_ok=False)
    for name,(x,y) in variants.items():
        target=out/(name+'.rs');target.write_text(generated(template,x,y))
        receipt['cases'][name]=run_case(verus,target,name,a.timeout)
        print(name,receipt['cases'][name]['verification'],flush=True)
    receipt['positive_verified']=3;receipt['negative_cases']=3;receipt['intended_negative_postconditions']=4
    receipt['ordinary_cargo_or_runtime_changes']=False
    (out/'evidence.json').write_text(json.dumps(receipt,indent=2)+'\n')
if __name__=='__main__':main()
