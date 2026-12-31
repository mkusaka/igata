import hashlib,json,os,pathlib,re,subprocess,sys
repo,compiler,ct,root=map(pathlib.Path,sys.argv[1:5]);case=sys.argv[5]
assert case in ('snapshot','import_budget','snapshot_cost')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(compiler)=='01355ae4faac69218fc1489a3c8d430740a1947b8f6e491db586d417dd8f36c9'
lib=list(ct.rglob('libigata-*.rlib'));assert len(lib)==1
dirs=sorted({p.parent.resolve(strict=True) for pat in ('*.rlib','*.rmeta','*.so') for p in ct.rglob(pat)})
source=repo/'tests'/f'{case}.rs'
target=root/'test-bin'
args=[os.environ['RUSTC'],'--edition=2024','--test',str(source),'--extern',f'igata={lib[0]}','-C','lto=thin','-C','opt-level=3','-C','codegen-units=1','-C','link-arg=-fuse-ld=mold','-C','debuginfo=0','-o',str(target)]
for d in dirs:args.extend(['-L','dependency='+str(d)])
def run(label,commands):
    p=subprocess.run(commands,cwd=repo,env={**os.environ,'TMPDIR':str(root),'TEMP':str(root)},capture_output=True,timeout=120)
    (root/(label+'.stdout')).write_bytes(p.stdout);(root/(label+'.stderr')).write_bytes(p.stderr)
    if p.returncode!=0:
        print(p.stdout.decode(errors='replace')[-5000:]);print(p.stderr.decode(errors='replace')[-5000:]);raise RuntimeError(label+' failed')
    return p.stdout.decode(errors='replace')
run('compile',args)
arg=[str(target),'--test-threads=1','--nocapture']
if case=='snapshot_cost':arg+=['--ignored']
out=run('actual',arg)
m=re.findall(r'test result: ok\. (\d+) passed; 0 failed; 0 ignored;',out)
expected={'snapshot':12,'import_budget':2,'snapshot_cost':1}[case]
assert m==[str(expected)],m
e={'case':case,'status':'actual_pass','source_sha256':sha(source),'source_file':source.relative_to(repo).as_posix(),'compiler_sha256':sha(compiler),'linked_libigata_sha256':sha(lib[0]),'test_binary_sha256':sha(target),'pass':expected,'fail':0,'ignored':0,'log_sha256':sha(root/'actual.stdout'),'stderr_sha256':sha(root/'actual.stderr'),'compile_stdout_sha256':sha(root/'compile.stdout'),'compile_stderr_sha256':sha(root/'compile.stderr')}
if case=='snapshot_cost':
    results=[]
    for b,op,n,w,p50,p95,p99 in re.findall(r'snapshot bytes=(\d+) operation=(\S+) samples=(\d+) warmups=(\d+) p50_ns=(\d+) p95_ns=(\d+) p99_ns=(\d+)',out):
        row=dict(bytes=int(b),operation=op,samples=int(n),warmups=int(w),p50_ns=int(p50),p95_ns=int(p95),p99_ns=int(p99));assert 0<=row['p50_ns']<=row['p95_ns']<=row['p99_ns']
        assert row['samples']==101 and row['warmups']==3;results.append(row)
    assert len(results)==6 and {(x['bytes'],x['operation']) for x in results}=={(n,op) for n in (65536,4194304) for op in ('deep_fork','checkpoint_clone','first_write_detach')}
    e['diagnostic_distributions']=results
    e['scope']='Exact existing rotated-order microbenchmark. Native local test harness using embedded snapshot implementation; measured clone/fork/first write, not whole-process RSS, cross-host comparison, or complete performance acceptance.'
(root/'receipt.json').write_text(json.dumps(e,indent=2)+'\n')
print(out)
