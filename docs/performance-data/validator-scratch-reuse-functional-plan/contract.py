import hashlib, json, os, re, stat
from pathlib import Path
from typing import NamedTuple

FIXTURE_PINS = {
 'regular':(98950,'582a44678760f6326aa75839e9f9b2faafa09a3498ded52bf8246882d8075392'),
 'invalid_unused':(98912,'5ec75d115423fed8e2f0ca6b04316b04eca6838596f082d59bb684c952116a84'),
 'invalid_dual':(98911,'d61afb5d12cf313b092d8e8eca785bad677e0262c98e8b9a851a5f7af1213fb8'),
 'relaxed':(99122,'b3c87bf1c9bb7333af06ded105b3b11358d9e44e344f7aebe849a99b5af9ade0'),
 'invalid_relaxed':(99027,'ff0b897b3adca4f2e749056ce2fcd3cc1eeb471d43047736226c99fe023ad475'),
}
UNRELATED=b'scratch-reuse-unrelated\n'
def require(ok, reason):
    if not ok: raise ValueError(reason)
def sha(b): return hashlib.sha256(b).hexdigest()
def fixtures():
    pad='nop '*4096
    parts=[
        '(module (type $s (struct (field i32))) (import "env" "unused" (func))',
        '(func $leaf (param i32) (result i32) local.get 0 i32.const 1 i32.add)',
        '(func (export "run") (result i32) (local (ref $s)) '+pad+'i32.const 7 struct.new $s local.set 0 local.get 0 struct.get $s 0 call $leaf)',
        '(func (export "alias_a") (result i32) '+pad+'i32.const 17)',
        '(func (export "alias_b") (result i32) '+pad+'i32.const 17)',
        '(func (export "typed") (result i32) (local (ref $s)) '+pad+'i32.const 42 struct.new $s local.set 0 local.get 0 struct.get $s 0)',
        '(func (result i32) (local (ref $s)) '+pad+'i32.const 2 struct.new $s local.set 0 local.get 0 struct.get $s 0)',
        '(func (export "tail") (result i32) '+pad+'i32.const 5)',
    ]
    def module(p): return ('\n'.join(p)+')\n').encode('ascii')
    invalid_unused=parts.copy();invalid_unused[6]='(func (result i32) (local (ref $s)) '+pad+'local.get 0 struct.get $s 0)'
    invalid_dual=invalid_unused.copy();invalid_dual[3]='(func (export "alias_a") (result i32) '+pad+'i64.const 1)'
    relaxed_body='(func (export "relaxed") (param i32) (result i32) local.get 0 if (result i32) unreachable i32.const 0 f64.sqrt drop block f64.const 0 ref.is_null end else i32.const 7 end)'
    f={'regular':module(parts),'invalid_unused':module(invalid_unused),'invalid_dual':module(invalid_dual),'relaxed':module(parts+[relaxed_body]),'invalid_relaxed':module(parts+['(func (export "relaxed") (param i32) (result i32) unreachable local.get 999)'])}
    require({k:(len(v),sha(v)) for k,v in f.items()}==FIXTURE_PINS,'fixture identity')
    return f
class Cell(NamedTuple):
    fixture:str; scope:str; jobs:int; crates:int; relaxed:bool; phase:str; arm:str
    def destination(self):
        return ('regular' if self.phase=='reject' else self.fixture,self.scope,self.jobs,self.crates,self.arm)
    def argv(self,binary,fixture,out):
        argv=[str(binary),'compile',str(fixture),'-o',str(out),'--jobs',str(self.jobs),'--split','2','--split-crates',str(self.crates),'--debug-map']
        if self.scope=='filtered': argv+=['--entry','run']
        if self.relaxed: argv+=['--relaxed-dead-code']
        return argv

def matrix():
    rows=[]
    for name,relaxed,plans in [('regular',False,[(1,(0,1,2,4,9)),(2,(1,4))]),('relaxed',True,[(2,(1,4))])]:
        for crates,jobs_list in plans:
            for jobs in jobs_list:
                for scope in ('full','filtered'):
                    for phase in ('first','repeat'):
                        for arm in ('A','B'):
                            rows.append(Cell(name,scope,jobs,crates,relaxed,phase,arm))
    for name,scope,relaxed in [('invalid_unused','filtered',False),('invalid_dual','full',False),('relaxed','filtered',False),('invalid_relaxed','filtered',True)]:
        for jobs in (1,2,4,9):
            for arm in ('A','B'):
                rows.append(Cell(name,scope,jobs,1,relaxed,'reject',arm))
    require(len(rows)==104 and len(set(rows))==104,'matrix size/uniqueness')
    require(sum(r.phase=='first' for r in rows)==36 and sum(r.phase=='repeat' for r in rows)==36 and sum(r.phase=='reject' for r in rows)==32,'matrix phase counts')
    return tuple(rows)

def _file_identity(s):
    return (s.st_dev,s.st_ino,s.st_mode,s.st_size,s.st_mtime_ns,s.st_ctime_ns)
def snapshot(root):
    root=Path(root)
    require(stat.S_ISDIR(root.lstat().st_mode),'output not regular directory')
    entries=[]; debug=None; marker=None; unrelated=None; leaves=0; runs=0
    def visit(d):
        nonlocal debug,marker,unrelated,leaves,runs
        for p in sorted(d.iterdir(),key=lambda p:p.name):
            rel=p.relative_to(root).as_posix();s=p.lstat()
            require('.igata-writing' not in p.relative_to(root).parts,'staging residue')
            if stat.S_ISDIR(s.st_mode):
                entries.append((rel,'dir',stat.S_IMODE(s.st_mode),None,None,None));visit(p)
            elif stat.S_ISREG(s.st_mode):
                b=p.read_bytes();s2=p.lstat()
                require(_file_identity(s)==_file_identity(s2) and len(b)==s.st_size,'output file changed during snapshot')
                entries.append((rel,'file',stat.S_IMODE(s.st_mode),len(b),sha(b),s.st_mtime_ns))
                if rel=='functions.json': debug=json.loads(b)
                if rel=='.igata-generated': marker=b
                if rel=='scratch-reuse-unrelated.txt': unrelated=b
                if p.suffix=='.rs':
                    leaves+=b.count(b'fn leaf1(');runs+=b.count(b'fn f2(')
            else: raise ValueError('nonregular generated tree object')
    visit(root)
    return {'entries':sorted(entries),'debug':debug,'marker':marker,'unrelated':unrelated,'leaf1':leaves,'f2':runs}

def shape(s,name,scope):
    expected=[1,2,3,3,5,None,7] if scope=='full' else [1,2,None,None,None,None,None]
    if name=='relaxed': expected.append(8 if scope=='full' else None)
    require(s['marker']==b'1\n' and s['unrelated']==UNRELATED,'marker or unrelated content')
    require(s['leaf1']==1 and s['f2']==1,'actual leaf/final path markers')
    rows=s['debug'];require(isinstance(rows,list) and len(rows)==len(expected),'debug-map rows')
    last=0
    for i,(r,e) in enumerate(zip(rows,expected),1):
        require(type(r) is dict and set(r)=={'index','source_start','source_end','emitted'},'debug-map keys')
        require(type(r['index']) is int and r['index']==i and ((type(r['emitted']) is int and r['emitted']==e) if e is not None else r['emitted'] is None),'debug-map identity')
        a,b=r['source_start'],r['source_end'];require(type(a) is int and type(b) is int and last<=a<b,'debug-map range');last=b

def content_state(s):
    return {**s,'entries':[e[:-1] for e in s['entries']]}

NEG_KIND={'invalid_unused':'uninitialized local: 0','invalid_dual':'type mismatch','relaxed':'type mismatch','invalid_relaxed':'unknown local 999'}

def child_ok(row,expected_exit):
    require(type(row['exit']) is int and row['exit']==expected_exit and row['guard'] is None,'exit or resource guard')
    require(type(row['stdout']) is bytes and type(row['stderr']) is bytes,'raw output not bytes')

def check_cli(records):
    expected=matrix();require(len(records)==len(expected),'incomplete CLI records')
    states={};unpaired={};negative_serial={};first=repeat=reject=0
    for index,(cell,row) in enumerate(zip(expected,records)):
        require(row['cell']==cell,f'wrong CLI cell {index}')
        dst=cell.destination();before=row['before'];after=row['after']
        if cell.phase in ('first','repeat'):
            child_ok(row,0);require(not row['stdout'] and not row['stderr'],'unexpected positive compiler output')
            shape(after,cell.fixture,cell.scope)
            if cell.phase=='first':
                first+=1;require(before is None and dst not in states,'first destination already used')
                states[dst]=after
            else:
                repeat+=1;require(dst in states and before==states[dst] and after==before,'regeneration changed tree/file mtime')
            pair=(cell.fixture,cell.scope,cell.jobs,cell.crates,cell.relaxed,cell.phase)
            if cell.arm=='A':
                require(pair not in unpaired,'duplicate A');unpaired[pair]=content_state(after)
            else:
                require(pair in unpaired and unpaired.pop(pair)==content_state(after),'baseline/candidate tree differs')
        else:
            reject+=1;child_ok(row,1);require(row['stdout']==b'','unexpected negative stdout')
            require(dst in states and before==states[dst] and after==before,'failed validation changed tree/file mtime')
            shape(after,'regular',cell.scope)
            # Source error.rs35–41 + main.rs4–8; one exact semantic error line.
            m=re.fullmatch(rb'igata: ([^\r\n]+) \(at offset 0x([0-9a-f]+)\)\n',row['stderr'])
            require(m is not None and NEG_KIND[cell.fixture].encode('ascii') in m.group(1),'wrong validation-stage diagnostic')
            require(int(m.group(2),16)>0,'missing validation offset')
            key=cell.fixture
            if cell.arm=='A' and cell.jobs==1:
                require(key not in negative_serial,'duplicate serial oracle');negative_serial[key]=row['stderr']
            else:
                require(key in negative_serial and negative_serial[key]==row['stderr'],'first semantic error differs')
    require(not unpaired and set(negative_serial)==set(NEG_KIND) and (first,repeat,reject)==(36,36,32),'unpaired/incomplete CLI')
    return {'tested_cli':first+repeat+reject,'first':first,'repeat':repeat,'negative':reject}

TESTS={
 'unit':('partition::scratch_reuse_tests::scratch_scheduler_preserves_attempts_and_error_order','partition::scratch_reuse_tests::fresh_and_reused_validator_scalar_state_and_errors','partition::scratch_reuse_tests::grouped_nondefault_locals_reuse_and_reset_on_error','partition::scratch_reuse_tests::fresh_and_reused_shared_flag'),
 'compiler_parallel':('parallel_codegen_is_byte_identical',),
 'compiler_invalid':('rejects_bad_inputs_including_unused_code',),
 'output':('regeneration_preserves_unchanged_files_and_unrelated_content','late_validation_failure_preserves_each_preexisting_file','unrelated_marker_and_competing_writer_are_preserved','symlinks_in_destinations_and_marker_are_rejected'),
 'relaxed':('relaxed_validation_is_explicit_and_checks_dead_immediates',),
 'leaf':('leaf_budgets_frame_bounds_and_duplicate_targets','inline_checkpoints_match_dispatch_for_effects_depth_and_batches'),
}
def check_test_stdout(stdout,expected):
    lines=stdout.decode('utf-8','strict').splitlines()
    counts=[re.fullmatch(r'running (\d+) tests?',x) for x in lines]
    counts=[int(m.group(1)) for m in counts if m is not None]
    require(counts==[len(expected)],'unexpected test harness count')
    seen=[]
    for line in lines:
        if line.startswith('test ') and not line.startswith('test result:'):
            m=re.fullmatch(r'test ([A-Za-z0-9_:]+) \.\.\. ok',line)
            require(m is not None,'failed/ignored/malformed test row');seen.append(m.group(1))
    require(len(seen)==len(expected) and len(set(seen))==len(seen) and set(seen)==set(expected),'unexpected selected test names')
    summaries=[x for x in lines if x.startswith('test result:')]
    require(len(summaries)==1,'unexpected test summary count')
    m=re.fullmatch(r'test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; (\d+) filtered out; finished in [0-9]+(?:\.[0-9]+)?s',summaries[0])
    require(m is not None and int(m.group(1))==len(expected),'bad selected test summary')
    return {'passed':len(seen),'filtered':int(m.group(2))}

def check_tests(records):
    require(len(records)==len(TESTS),'test group count')
    count=0
    for row,(name,expected) in zip(records,TESTS.items()):
        require(row['group']==name,'test group order')
        child_ok(row,0)
        count+=check_test_stdout(row['stdout'],expected)['passed']
    require(count==13,'selected test count')
    return {'selected_tests':count,'groups':len(TESTS)}
