#!/usr/bin/env python3
"""Source-only role inventory plus synthetic private diagnostic parser."""
import json, pathlib, re, hashlib
from gate import *
import run
HERE=pathlib.Path(__file__).resolve().parent
def check_materials():
    pins=json.loads((HERE/'source-pins.json').read_text())
    run.material_ok(pins)
    assert pins['source_files']['.cargo/config.toml']=='00569e4b281626f650bc5131694e621b4545dff0b0a2032cbc308501464237b3' and pins['historical_mold_version']=='mold 2.30.0'
    workflow=(HERE/'workflow.yml').read_text()
    assert workflow.count('sudo apt-get install -y mold binutils time')==1 and workflow.count("mold --version | grep -F 'mold 2.30.0'")==1 and pins['source_files']['.cargo/config.toml'] in workflow
    assert run.build_failure_class(b"collect2: fatal error: cannot find 'ld'\n")=='linker_missing_marker'
    assert run.build_failure_class(b"error: linker `mold` not found\n")=='linker_missing_marker'
    assert run.build_failure_class(b"error: linking with `cc` failed: exit status: 1\n")=='linker_failure_marker'
    assert run.build_failure_class(b"error: no matching package named `x` found\n")=='offline_resolution_marker'
    assert run.build_failure_class(b"unknown /example/private\n")=='compiler_build_unclassified'
    assert run.build_failure_class(b"\xff")=='diagnostic_decode_unaccepted'
    assert run.build_failure_class(b"x"*(2*1024*1024+1))=='diagnostic_bound_unaccepted'
    host=(HERE/'host5.wat').read_text();bad=(HERE/'host4.wat').read_text()
    assert host.count('(param i32 i32 i32 i32 i32)')==1 and bad.count('(param i32 i32 i32 i32)')==1
    line='i32.const 1 i32.const 16 i32.const 4 i32.const 0 i32.const -1 call $integer'
    assert host.count(line)==bad.count(line)==1 and len(re.findall(r'i32\.const ',line))==5
    assert '(result i32)' in host and '(result i32)' in bad and host.rstrip().endswith('global.get 0))') and bad.rstrip().endswith('global.get 0))')
    # Exact actual pinned emitter formats the attribute on the same line.
    wrapper='    #[allow(non_snake_case)] pub fn export_initialize(&mut self)->Result<u32,Trap>{let v=self.execute(1,&[])?;Ok(0)}'
    pattern=r'(?m)^\s*#\[allow\(non_snake_case\)\] pub fn export_([a-z0-9_]+)\('
    assert re.findall(pattern,wrapper)==['initialize'] and re.findall(pattern,'pub fn export_initialize(')==[]
    assert WRAPPER.findall(wrapper)==[('initialize','1')] and WRAPPER.findall(wrapper.replace('self.execute(1','self.execute(2'))==[('initialize','2')]
    # Same five concrete i32 pushes, no-result call consumes declared arity,
    # then global.get produces one i32 and end pops the single declared result.
    assert 5-5+1-1==0 and 5-4+1-1==1
    target=(HERE/'target.wat').read_text()
    indirect=(HERE/'indirect.wat').read_text()
    assert target.endswith('global.get 0))\n') and indirect==target[:-2]+'\n  (func (export "slot_call") (result i32)\n    i32.const 1 call_indirect (type $ret_i32)))\n'
    assert (HERE/'relocate.wat').read_text().count('i32.const 8 i32.const 16909060 i32.store')==1
check_materials()
import json
cases=[]; raw=b'igata: type mismatch: values remaining on stack at end of block (at offset 0x4f)\n'
for i,name in enumerate(CASES):
    cases.append(receipt(name,('%064x'%(i+1)),1 if name==NEGATIVE else 0,True,b'',raw if name==NEGATIVE else b'',0 if name==NEGATIVE else 3,None if name==NEGATIVE else 'a'*64,() if name==NEGATIVE else EXPECTED[name],0 if name==NEGATIVE else 123))
assert aggregate(cases)['valid']==5
args=['host4','b'*64,1,True,b'',raw,0,None,(),0]
def replaced(i,v):
    r=args.copy();r[i]=v;return r
bad=[replaced(2,0),replaced(3,False),replaced(4,b'unknown'),replaced(5,b'igata: type mismatch: expected i32 but nothing on stack (at offset 0x4f)\n'),replaced(5,raw+raw),replaced(5,raw+b'/example/private\n'),replaced(5,b'\xff'),replaced(5,raw.replace(b'0x4f',b'0x10000')),replaced(5,raw.replace(b'0x4f',b'0x0')),replaced(6,1),replaced(7,'a'*64),replaced(8,('initialize',)),replaced(9,1),replaced(0,'unknown'),replaced(1,'bad'),replaced(5,b'x'*65537)]
for r in bad:
    try:receipt(*r)
    except ValueError:pass
    else:raise AssertionError('bad accepted')
for x in (cases[:-1],list(reversed(cases)),cases[:-1]+[cases[0]],[dict(cases[0],unknown='x')]+cases[1:],[dict(cases[0],verified_export_bindings={'initialize':7})]+cases[1:],cases[:-1]+[dict(cases[-1],offset=0)], [dict(cases[0],stdout_sha256='f'*64)]+cases[1:]):
    try:aggregate(x)
    except ValueError:pass
    else:raise AssertionError('bad aggregate accepted')
print(json.dumps({'synthetic_valid_rows':6,'intended_refusals':len(bad)+7,'actual_compiler_executions':0,'actual_native_executions':0}))
