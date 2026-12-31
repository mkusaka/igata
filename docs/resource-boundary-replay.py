import collections, hashlib, json, os, pathlib, re, subprocess, sys
repo, compiler, root, case = map(pathlib.Path, sys.argv[1:])
case=str(case)
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(compiler)=='01355ae4faac69218fc1489a3c8d430740a1947b8f6e491db586d417dd8f36c9'
def run(label,args,extra=None):
    args=[str(a) for a in args]
    p=subprocess.run(args, cwd=repo, env=os.environ | (extra or {}), capture_output=True, timeout=120)
    (root/(label+'.stdout')).write_bytes(p.stdout); (root/(label+'.stderr')).write_bytes(p.stderr)
    if p.returncode:
        print(p.stderr.decode(errors='replace')[-8000:],flush=True)
        raise RuntimeError(label+' exit '+str(p.returncode))
    return p.stdout
flags=[]
name='tests/leaf.rs'
source=(repo/name).read_text()
if case=='continuation':
    name='tests/guests/continuation_limits.wat'
    source=(repo/name).read_text()
    input_text=source
    driver=(repo/'tests/fixtures/continuation_limits.in').read_text()
    extra={'CARGO_PROFILE_DEV_PANIC':'abort'}
else:
    source=source.split('fn inline_checkpoints_match_dispatch_for_effects_depth_and_batches()',1)[1]
    matches=re.findall(r'r#"([\s\S]*?)"#',source)
    assert len(matches)==2
    input_text,driver=matches
    extra={}
    flags=['--split','1','--split-crates','4' if case=='split4' else '1']
    if case=='profiled': flags+=['--profile-funcs']
(root/'input.wat').write_text(input_text)
guest=root/'guest'
run('generate',[compiler,'compile',root/'input.wat','-o',guest,*flags])
assert (guest/'src/lib.rs').exists()
(guest/'src/main.rs').write_text(driver)
manifest=guest/'Cargo.toml'
run('lock',[os.environ['CARGO'],'generate-lockfile','--offline','--manifest-path',manifest])
metadata=json.loads(run('metadata',[os.environ['CARGO'],'metadata','--format-version','1','--locked','--offline','--manifest-path',manifest]))
names=sorted(p['name'] for p in metadata['packages'])
assert all(p['source'] is None and pathlib.Path(p['manifest_path']).resolve().is_relative_to(guest.resolve()) for p in metadata['packages'])
assert 'igata-guest' in names and len(names)<=6
tree={p.relative_to(guest).as_posix():sha(p) for p in sorted(guest.rglob('*')) if p.is_file()}
stdout=run('ordinary',[os.environ['CARGO'],'run','--offline','--locked','--quiet','-j1','--manifest-path',manifest,'--target-dir',root/'target'],extra)
assert tree=={p.relative_to(guest).as_posix():sha(p) for p in sorted(guest.rglob('*')) if p.is_file()}
counts=collections.Counter()
if case!='continuation':
    rows=stdout.decode().splitlines()
    assert len(rows)==12030, len(rows)
    coordinates=set()
    for row in rows:
        tokens=row.split()
        if tokens[0]=='write':
            key=(tokens[0],int(tokens[1]),int(tokens[2]))
            assert 0<=key[1]<=1 and 0<=key[2]<=10
            result=tokens[3]
            remaining=int(tokens[4])
            assert remaining<=key[2]
        elif tokens[0]=='count':
            key=(tokens[0],int(tokens[1]),int(tokens[2]),int(tokens[3]))
            assert key[1] in (0,1) and key[2] in (4,5,6,16) and 0<=key[3]<=1500
            result=tokens[4]
            remaining=int(tokens[5])
            assert remaining<=key[3]
            if result.startswith('Ok'): assert result=='Ok(130)'
        else: raise ValueError(row)
        assert key not in coordinates
        coordinates.add(key)
        assert result in ('Ok(())','Ok(130)','Err(FuelExhausted)','Err(StackOverflow)'), result
        counts[tokens[0]+' '+result]+=1
    assert stdout.decode().splitlines().count('write 1 4 Err(FuelExhausted) 0 [1, 0]')==1
    assert counts['count Ok(130)']>0 and counts['count Err(StackOverflow)']>0 and counts['count Err(FuelExhausted)']>0
else:
    assert stdout==b''
result={'case':case,'status':'actual_pass','source_file':name,'source_file_sha256':sha(repo/name),'input_wat_sha256':sha(root/'input.wat'),'driver_sha256':sha(guest/'src/main.rs'),'generation_flags':flags,'packages':names,'generated_tree':tree,'ordinary_stdout_sha256':sha(root/'ordinary.stdout'),'ordinary_stderr_sha256':sha(root/'ordinary.stderr'),'trace_rows':len(stdout.decode().splitlines()),'trace_counts':counts,'panic_override':extra,'exits':{k:0 for k in ('generate','lock','metadata','ordinary')}}
(root/'receipt.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps({k:v for k,v in result.items() if k!='generated_tree'}),flush=True)
