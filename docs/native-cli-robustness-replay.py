import hashlib,json,os,pathlib,re,subprocess,sys
repo,compiler,compiler_target,root=map(pathlib.Path,sys.argv[1:5])
case=sys.argv[5]
assert case in ('run','robustness')
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(compiler)=='01355ae4faac69218fc1489a3c8d430740a1947b8f6e491db586d417dd8f36c9'
def one(crate):
    choices=list(compiler_target.rglob('lib'+crate+'-*.rlib'))
    assert len(choices)==1,(crate,len(choices))
    return choices[0].resolve(strict=True)
dirs=sorted({p.parent.resolve(strict=True) for pat in ('*.rlib','*.rmeta','*.so') for p in compiler_target.rglob(pat)})
env=dict(os.environ,TMPDIR=str(root),TEMP=str(root),CARGO_BIN_EXE_igata=str(compiler))
source=repo/'tests'/f'{case}.rs'
testbin=root/'test-bin'
args=[os.environ['RUSTC'],'--edition=2024','--test',str(source),'--extern',f'igata={one("igata")}','--extern',f'wat={one("wat")}','-C','lto=thin','-C','opt-level=3','-C','codegen-units=1','-C','link-arg=-fuse-ld=mold','-C','debuginfo=0','-o',str(testbin)]
for d in dirs: args.extend(['-L','dependency='+str(d)])
def record(label,command,extra=None,limit=180):
    p=subprocess.run(command, cwd=repo,env=env | (extra or {}),capture_output=True,timeout=limit)
    (root/(label+'.stdout')).write_bytes(p.stdout)
    (root/(label+'.stderr')).write_bytes(p.stderr)
    print(label,'exit',p.returncode,flush=True)
    if p.returncode!=0:
        print(p.stdout.decode(errors='replace')[-8000:]);print(p.stderr.decode(errors='replace')[-4000:])
        raise RuntimeError(label+' failed')
    return p
record('compile',args)
result=record('normal',[str(testbin),'--test-threads=1','--nocapture'])
text=result.stdout.decode()
m=re.findall(r'test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;',text)
assert m==([('16','2')] if case=='run' else [('5','0')]),m
out={'case':case,'status':'actual_pass','source_file':source.relative_to(repo).as_posix(),'source_sha256':sha(source),'compiler_sha256':sha(compiler),'linked_libraries':{p.name:sha(p) for p in sorted(compiler_target.rglob('*.rlib'))},'test_binary_sha256':sha(testbin),'normal_counts':{'passed':int(m[0][0]),'ignored':int(m[0][1]),'failed':0},'named_passes':re.findall(r'test ([A-Za-z0-9_]+) \.\.\. ok',text),'raw_log_sha256':{f.name:sha(f) for f in root.glob('*.stdout')},'stderr_sha256':{f.name:sha(f) for f in root.glob('*.stderr')}}
assert len(out['named_passes'])==int(m[0][0])
(root/'receipt.json').write_text(json.dumps(out,indent=2)+'\n')
print(text[-5500:])
