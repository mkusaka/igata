#!/usr/bin/env python3
"""Experimental actual ordinary producer comparison: same fixtures, separate source shape selectors."""
import argparse,hashlib,json,os,re,subprocess,sys,tomllib
from pathlib import Path
NAMES=('nested','alias','choice','typed_choice','trapping')
PARAMS=(3,2,4,4,2)
CALL_COUNTS=(2,2,1,1,1)
PART=re.compile(r'part[0-9]+\.rs\Z')
GROUP=re.compile(r'group([0-9]+)\.rs\Z')
INCLUDE=re.compile(rb'^include!\("(part[0-9]+\.rs)"\);\n',re.M)
def need(c,m):
    if not c:raise ValueError(m)
def sha(b):return hashlib.sha256(b).hexdigest()
def tree(root):
    files={}
    for p in sorted(root.rglob('*')):
        need(not p.is_symlink(),'unexpected generated symlink')
        if p.is_file():files[p.relative_to(root).as_posix()]=p.read_bytes()
        else:need(p.is_dir(),'unexpected generated nonfile')
    return files
def brace_body(data,pattern,oracle):
    hits=list(re.finditer(pattern,data))
    need(len(hits)==1,'missing or ambiguous actual function signature')
    start=hits[0].end()-1;need(data[start]==123,'non-brace function opening')
    depth=1;i=start+1
    while i<len(data):
        skip=oracle.noncode(data,i)
        if skip is not None:i=skip;continue
        if data[i]==123:depth+=1
        elif data[i]==125:
            depth-=1
            if depth==0:return data[start:i+1]
        i+=1
    raise ValueError('unterminated actual emitted function')
def bindings(files,oracle):
    root=files['src/lib.rs']
    body=brace_body(root,rb'fn export\(name:&str\)->Option<usize>\s*\{',oracle)
    export_rows=re.findall(rb'^"([A-Za-z_][A-Za-z_0-9]*)"=>Some\(([0-9]+)\),$',body,re.M)
    mapped={name.decode():int(i) for name,i in export_rows}
    need(len(export_rows)==len(mapped)==len(NAMES) and mapped==dict(zip(NAMES,range(len(NAMES)))),'exact fixture export mapping mismatch')
    table=re.findall(rb'static FUNCS:&\[Func\]=&\[\n(.*?)\n\];',root,re.S)
    need(len(table)==1,'missing or ambiguous actual FUNC table')
    rows=table[0].splitlines();need(len(rows)==len(NAMES),'fixture FUNC count mismatch')
    result={}
    for i,(name,params,row) in enumerate(zip(NAMES,PARAMS,rows)):
        m=re.fullmatch(rb'Func::scalar\(([0-9]+),([0-9]+),([0-9]+),Some\(f([0-9]+)\)\),',row)
        need(m is not None,'unfamiliar fixture scalar FUNC row')
        p,r,s,f=map(int,m.groups());need(p==params and r==1 and s>=p and f==i,'actual FUNC/slot/target mismatch')
        result[name]={'index':i,'slots':s,'func_row':row.decode()}
    return result
def layout(files,shards):
    root=files['src/lib.rs']
    parts={n for n in files if n.startswith('src/') and PART.fullmatch(n.removeprefix('src/'))}
    need(bool(parts),'no actual part source')
    seen={}
    def load(parent,data):
        for m in INCLUDE.finditer(data):
            n='src/'+m[1].decode()
            need(n in parts and n not in seen,'invalid or duplicate actual part include')
            seen[n]=parent
    if shards==0:
        need('src/support.rs' not in files and not any(GROUP.fullmatch(n.removeprefix('src/')) for n in files if n.startswith('src/')),'unexpected shard layout')
        load('src/lib.rs',root)
    else:
        support='src/support.rs';need(support in files,'missing actual support source')
        need(files[support].count(b'pub use runtime::*;')==1,'support runtime helper visibility')
        manifest=tomllib.loads(files['Cargo.toml'].decode())
        sm=tomllib.loads(files['src/support/Cargo.toml'].decode())
        need(manifest['dependencies']['igata-support']['path']=='src/support' and sm['lib']['path']=='../support.rs' and sm['package']['name']=='igata-support','actual support crate binding')
        groups={int(GROUP.fullmatch(n.removeprefix('src/'))[1]) for n in files if n.startswith('src/') and GROUP.fullmatch(n.removeprefix('src/'))}
        need(groups==set(range(shards)),'fixture actual shard count mismatch')
        for i in sorted(groups):
            group=f'src/group{i}.rs';gm=tomllib.loads(files[f'src/group{i}/Cargo.toml'].decode())
            need(root.count(f'use igata_group{i}::*;'.encode())==1 and manifest['dependencies'][f'igata-group{i}']['path']==f'src/group{i}','root group binding mismatch')
            need(gm['lib']['path']==f'../group{i}.rs' and gm['dependencies']['igata-support']['path']=='../support','group child/support manifest mismatch')
            need(files[group].count(b'use igata_support::*;')==1,'group support visibility')
            load(group,files[group])
    need(set(seen)==parts,'unreferenced actual part')
    return seen
def shape(files,mode,shards,oracle):
    b=bindings(files,oracle);part_owners=layout(files,shards)
    runtime=files['src/runtime.rs']
    if mode=='candidate':need(runtime.count(oracle.HELPER)==1,'candidate runtime exact helper body missing')
    else:need(oracle.NAME not in runtime,'reference unexpectedly contains helper')
    source={k:files[k] for k in ('src/lib.rs','src/support.rs') if k in files}
    source.update({n:files[n] for n in part_owners})
    def unique(name):
        pattern=rb'\bfn '+name.encode()+rb'\([^{}]*?\)\s*(?:->[^{}]+)?\s*\{'
        hits=[(n,data) for n,data in source.items() if re.search(pattern,data)]
        need(len(hits)==1,'actual exported function source missing/duplicated: '+name)
        n,data=hits[0];body=brace_body(data,pattern,oracle);return n,body
    rows={}
    for name,expected_calls in zip(NAMES,CALL_COUNTS):
        mapping=b[name];i=mapping['index']
        file,body=unique(f'f{i}')
        leaf=None
        if re.search(rb'\bleaf'+str(i).encode()+rb'\(',body):
            leaf=unique(f'leaf{i}')
        bodies=[body]+([leaf[1]] if leaf else [])
        norms=[];count=0
        for d in bodies:
            normalized,c=oracle.normalize(d,mode=='candidate')
            norms.append(sha(normalized));count+=c
        raw_join=b'\n'.join(bodies)
        if mode=='candidate':
            need(count==expected_calls,'fixture did not exercise exact helper call count: '+name)
            if name=='nested':need(b'wasm_i32_add(wasm_i32_add(' in raw_join,'nested helper call missing')
            if name in ('choice','typed_choice'):need(b'wasm_i32_add((if ' in raw_join,'choice helper call missing: '+name)
        else:
            need(count==0 and raw_join.count(b'.wrapping_add(')==expected_calls,'fixture reference literal shape mismatch: '+name)
        rows[name]={**mapping,'dispatcher_file':file,'part_owner':part_owners.get(file),'dispatcher_sha256':sha(body),'leaf_file':leaf[0] if leaf else None,'leaf_sha256':sha(leaf[1]) if leaf else None,'normalized_bodies_sha256':norms,'helper_calls':count}
    return rows
def compare_shapes(a,b,shards,oracle):
    x=shape(a,'reference',shards,oracle);y=shape(b,'candidate',shards,oracle)
    need(b['src/runtime.rs'].replace(oracle.HELPER,b'',1)==a['src/runtime.rs'],'unrelated runtime change')
    for n in NAMES:
        for k in ('index','slots','func_row','normalized_bodies_sha256'):
            need(x[n][k]==y[n][k],'actual caller correspondence mismatch: '+n+'/'+k)
    return {'reference':x,'candidate':y,'shards':shards}
def generated(binary,fixture,out,shards):
    subprocess.run([binary,'compile',fixture,'-o',out,'--split-crates',str(shards),'--jobs','1'],check=True,timeout=120)
    return tree(out)
def consume(root,driver,files,target,env):
    main=root/'src/main.rs';need(not main.exists(),'unexpected generated main')
    main.write_bytes(driver)
    manifest=root/'Cargo.toml';e={**env,'CARGO_TARGET_DIR':str(target),'CARGO_NET_OFFLINE':'true','CARGO_BUILD_JOBS':'1','CARGO_INCREMENTAL':'0','CARGO_PROFILE_DEV_DEBUG':'0'}
    subprocess.run(['cargo','generate-lockfile','--offline','--manifest-path',manifest],env=e,check=True,timeout=90)
    child=subprocess.run(['cargo','run','--locked','--offline','--quiet','-j1','--manifest-path',manifest],env=e,capture_output=True,timeout=180)
    need(child.returncode==0,'ordinary generated Cargo execution failed')
    for n,data in files.items():need((root/n).read_bytes()==data,'generated source changed during consumption')
    need(main.read_bytes()==driver,'consumer source changed')
    return child.stdout,sha((root/'Cargo.lock').read_bytes())
def trace(stdout):
    ls=stdout.decode().splitlines()
    need(len(ls)==2 and ls[0]=='actual i32 helper cases: 5328' and ls[1].startswith('exact ordered fuel and trap trace: '),'unexpected common consumer receipt')
    values=json.loads(ls[1].split(': ',1)[1]);need(len(values)==6048 and all(type(v) is int and v>=0 for v in values),'invalid exact trace')
    return values
def main():
    p=argparse.ArgumentParser()
    for k in ('reference','candidate','negative','fixtures','normalizer-dir','out','scratch'):p.add_argument('--'+k,type=Path,required=True)
    a=p.parse_args();sys.path.insert(0,str(a.normalizer_dir));import normalize as oracle
    need(not a.out.exists() and not a.scratch.exists(),'expected fresh scratch')
    a.out.mkdir();a.scratch.mkdir()
    fixture=a.fixtures/'i32_add_helper.wat';driver=(a.fixtures/'i32_add_helper.in').read_bytes();direct=(a.fixtures/'i32_add_helper_direct.in').read_bytes()
    meta={'fixture_sha256':sha(fixture.read_bytes()),'driver_sha256':sha(driver),'direct_driver_sha256':sha(direct),'executables':{n:sha(getattr(a,n).read_bytes()) for n in ('reference','candidate','negative')}}
    need(len(set(meta['executables'].values()))==3,'non-distinct compiler builds')
    rows=[]
    for shards in (0,2):
        qa=a.scratch/f'ref-{shards}';qb=a.scratch/f'cand-{shards}'
        ba=generated(a.reference,fixture,qa,shards);bb=generated(a.candidate,fixture,qb,shards)
        shape_receipt=compare_shapes(ba,bb,shards,oracle)
        full=oracle.compare(qa,qb) if shards==0 else None
        oa,la=consume(qa,driver,ba,a.scratch/f'target-ref-{shards}',dict(os.environ))
        ob,lb=consume(qb,driver,bb,a.scratch/f'target-cand-{shards}',dict(os.environ))
        va,vb=trace(oa),trace(ob);need(va==vb and oa==ob and la==lb,'baseline/candidate actual common consumer trace/lock differs')
        (a.out/f'common-trace-{shards}.txt').write_bytes(oa)
        rows.append({'actual_shape':shape_receipt,'full_unsharded_normalization':full,'sharded_scope':'actual fixture binding/body correspondence and ordinary run; no full-shard proof inferred' if shards else None,'actual_trace_sha256':sha(oa),'cases_per_arm':5328,'exact_fuel_trap_values':len(va),'ordinary_generated_lock_sha256':la})
    direct_rows=[]
    for mode,exe,want in [('candidate',a.candidate,[1,0,4294967295]),('negative',a.negative,[4294967297,0,8589934591])]:
        g=a.scratch/('direct-'+mode);f=generated(exe,fixture,g,0)
        stdout,lock=consume(g,direct,f,a.scratch/('target-direct-'+mode),dict(os.environ))
        actual=json.loads(stdout);need(actual==want,'wrong or unavailable actual direct helper witness')
        good=[1,0,4294967295];need((actual==good)==(mode=='candidate'),'width mutant positive oracle unexpectedly accepted')
        direct_rows.append({'mode':mode,'actual':actual,'positive_oracle_matches':actual==good,'stdout_sha256':sha(stdout),'ordinary_generated_lock_sha256':lock,'exit':0})
    meta.update({'ordinary_fixture_comparisons':rows,'direct_helper_width_witness':direct_rows,'candidate_adopted':False,'runtime_performance_measured':False,'compiler_generation_performance_measured':False,'formal_proof_claim':False})
    (a.out/'ordinary-receipt.json').write_text(json.dumps(meta,sort_keys=True,indent=2)+'\n')
    print(json.dumps({'actual':True,'single_and_shard_cases_per_arm':2*5328,'direct_mutant_positive_oracle_rejected':True,'candidate_adopted':False}))
if __name__=='__main__':main()
