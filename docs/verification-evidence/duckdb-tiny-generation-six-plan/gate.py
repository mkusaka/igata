"""Private exact parser; no raw diagnostic text is public."""
import hashlib,re
CASES=('original','host5','relocate','target','indirect','host4')
NEGATIVE='host4'
EXPECTED={
    'original':('initialize','unavailable'),
    'host5':('initialize',),
    'relocate':('relocate',),
    'target':('slot_target',),
    'indirect':('slot_target','slot_call'),
}
EXPECTED_BINDINGS={
    'original':{'initialize':5,'unavailable':6},
    'host5':{'initialize':1},
    'relocate':{'relocate':0},
    'target':{'slot_target':0},
    'indirect':{'slot_target':0,'slot_call':1},
}
WRAPPER=re.compile(r'(?m)^\s*#\[allow\(non_snake_case\)\] pub fn export_([a-z0-9_]+)\(&mut self\)->Result<[^\n]+?,Trap>\{let v=self\.execute\(([0-9]+),&\[\]\)\?;')
KNOWN_ERROR=re.compile(rb'igata: type mismatch: values remaining on stack at end of block \(at offset 0x([0-9a-f]{1,4})\)\n')
HEX=re.compile(r'[0-9a-f]{64}')
def require(ok,reason):
    if not ok: raise ValueError(reason)
def sha(x):return hashlib.sha256(x).hexdigest()
def receipt(name,wat_sha,exit_code,guard,stdout,stderr,file_count,tree_sha,exports,bytes_total):
    require(name in CASES,'unknown fixed case')
    require(type(wat_sha) is str and HEX.fullmatch(wat_sha),'input digest')
    require(type(exit_code) is int and type(guard) is bool,'process facts')
    require(type(stdout) is bytes and type(stderr) is bytes,'raw streams')
    require(len(stdout)<=65536 and len(stderr)<=65536,'raw per-stream cap')
    require(type(file_count) is int and 0<=file_count<=128 and type(bytes_total) is int and 0<=bytes_total<=4*1024*1024,'bounded generated inventory')
    require(type(exports) is tuple and all(type(s) is str for s in exports),'fixed export list')
    row={'case':name,'wat_sha256':wat_sha,'exit':exit_code,'guard_clear':guard,'stdout_sha256':sha(stdout),'stderr_sha256':sha(stderr),'stdout_bytes':len(stdout),'stderr_bytes':len(stderr),'generated_file_count':file_count,'generated_bytes':bytes_total}
    require(guard and not stdout,'guard/stdout')
    if name==NEGATIVE:
        match=KNOWN_ERROR.fullmatch(stderr)
        require(exit_code==1 and match is not None,'expected exact type-stack rejection')
        offset=int(match.group(1),16)
        require(0<offset<65536,'bounded Wasm offset')
        require(file_count==0 and bytes_total==0 and tree_sha is None and not exports,'rejected fixture published output')
        row.update(classification='wasm_validation_type_stack_end',offset=offset,accepted=True)
    else:
        require(exit_code==0 and not stderr,'valid generate child')
        require(file_count>0 and bytes_total>0 and type(tree_sha) is str and HEX.fullmatch(tree_sha),'valid generated tree identity')
        require(exports==EXPECTED[name],'valid exact export inventory')
        row.update(classification='generation_only_pass',tree_sha256=tree_sha,verified_export_count=len(exports),verified_export_bindings=EXPECTED_BINDINGS[name],accepted=True)
    return row
def aggregate(rows):
    require(type(rows) is list and len(rows)==len(CASES) and all(type(x) is dict for x in rows),'six exact cases')
    require(tuple(row.get('case') for row in rows)==CASES,'case set/order')
    common={'case','wat_sha256','exit','guard_clear','stdout_sha256','stderr_sha256','stdout_bytes','stderr_bytes','generated_file_count','generated_bytes','classification','accepted'}
    for row in rows:
        name=row['case'];negative=name==NEGATIVE
        extra={'offset'} if negative else {'tree_sha256','verified_export_count','verified_export_bindings'}
        require(set(row)==common|extra and row['accepted'] is True and row['guard_clear'] is True,'exact sealed row shape')
        require(all(type(row[k]) is str and HEX.fullmatch(row[k]) for k in ('wat_sha256','stdout_sha256','stderr_sha256')),'sealed digest shape')
        require(row['stdout_bytes']==0 and row['stdout_sha256']==sha(b''),'sealed stdout')
        require(type(row['exit']) is int and row['exit']==(1 if negative else 0),'sealed process exit')
        if negative:require(row['classification']=='wasm_validation_type_stack_end' and type(row['offset']) is int and 0<row['offset']<65536 and row['generated_file_count']==row['generated_bytes']==0 and 0<row['stderr_bytes']<=65536,'sealed negative shape')
        else:require(row['classification']=='generation_only_pass' and row['stderr_bytes']==0 and row['stderr_sha256']==sha(b'') and type(row['tree_sha256']) is str and HEX.fullmatch(row['tree_sha256']) and 0<row['generated_file_count']<=128 and 0<row['generated_bytes']<=4*1024*1024 and row['verified_export_count']==len(EXPECTED[name]) and row['verified_export_bindings']==EXPECTED_BINDINGS[name],'sealed positive shape')
    require(len({row['wat_sha256'] for row in rows})==6,'distinct input identity')
    return {'status':'generation_only_exact_six_complete','valid':5,'intended_validation_rejection':1,'native_test_executed':False,'official_giant_cause_known':False,'production_changed':False}
