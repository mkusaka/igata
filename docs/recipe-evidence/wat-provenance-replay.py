import hashlib,json,pathlib,sys,subprocess,shutil,re,tarfile,tomllib,copy
repo,compiler,root=map(pathlib.Path,sys.argv[1:])
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def msha(data):return hashlib.sha256(data).hexdigest()
assert sha(compiler)=='01355ae4faac69218fc1489a3c8d430740a1947b8f6e491db586d417dd8f36c9'
base=root/'recipe'
original=repo/'recipes/wat'
assert {p.name for p in original.iterdir()}=={'gcd.wat','smoke.rs','igata.toml','igata.lock'}
shutil.copytree(original,base)
input_hashes={p.name:sha(p) for p in sorted(base.iterdir())}
lock=json.loads((base/'igata.lock').read_text())
assert lock['inputs']=={'recipe/smoke.rs':input_hashes['smoke.rs'],'source/gcd.wat':input_hashes['gcd.wat']}
assert lock['recipe_sha256']==input_hashes['igata.toml'] and lock['tool']=='wat'
execution={}
def run(label,args,expected=0):
    p=subprocess.run([str(a) for a in args],cwd=base,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=120)
    (root/(label+'.log')).write_bytes(p.stdout)
    execution[label]={'exit':p.returncode,'log_sha256':sha(root/(label+'.log'))}
    if p.returncode!=expected:
        print(p.stdout.decode(errors='replace')[-5000:],flush=True)
        raise RuntimeError(label+' exit differs')
    return p.stdout.decode(errors='replace')
for cmd in ('build','test','package'):
    log=run(cmd,[compiler,cmd,base/'igata.toml','--locked'])
    if cmd=='test':
        assert re.search(r'(?m)^test compare_with_host_gcd \.\.\. ok\s*$',log)
        assert len(re.findall(r'(?m)^test result: ok\. 1 passed; 0 failed; 0 ignored;',log))==1
    if cmd=='package':
        assert re.search(r'(?m)^\s*(Packaging|Packaged) igata-gcd|^\s*Packaged ',log) and 'Verifying' in log
work=base/'target/igata/igata-gcd';crate=work/'crate'
assert (base/'igata.lock').read_bytes()==(original/'igata.lock').read_bytes() and json.loads((crate/'igata.lock').read_text())==lock
assert sha(work/'guest.wasm')==lock['wasm_sha256'] and sha(work/'api.json')==lock['api_sha256']
assert sha(crate/'api.json')==lock['api_sha256']
bom=json.loads((crate/'bom.cdx.json').read_text())
def verify(bom,digest,locked):
    return (digest==locked['wasm_sha256'] and bom['bomFormat']=='CycloneDX'
      and bom['specVersion']=='1.5' and bom['metadata']['component']['licenses']==[{'expression':'MIT'}]
      and bom['metadata']['component']['name']=='igata-gcd'
      and any(c['type']=='file' and c['name']=='guest.wasm' and {'alg':'SHA-256','content':digest} in c['hashes'] for c in bom['components']))
assert verify(bom,sha(work/'guest.wasm'),lock)
tampered=copy.deepcopy(bom);tampered['components'][0]['hashes'][0]['content']='0'*64
assert not verify(tampered,sha(work/'guest.wasm'),lock)
assert not verify(bom,'0'*64,lock)
pkg=crate/'target/package/igata-gcd-0.1.0.crate'
assert pkg.is_file() and not pkg.is_symlink()
with tarfile.open(pkg,'r:gz') as a:
    files={}
    for member in a.getmembers():
        assert member.isfile() and member.name.startswith('igata-gcd-0.1.0/')
        name=member.name.split('/',1)[1]
        assert name not in files and name not in ('','..') and '..' not in pathlib.PurePosixPath(name).parts
        data=a.extractfile(member).read()
        files[name]=msha(data)
        if name not in ('Cargo.toml','Cargo.toml.orig','.cargo_vcs_info.json'):
            assert (crate/name).is_file() and data==(crate/name).read_bytes()
    assert {'igata.lock','Cargo.lock','LICENSE-IGATA','api.json','bom.cdx.json','tests/recipe_0.rs','Cargo.toml','src/lib.rs'}<=set(files)
    assert files['LICENSE-IGATA']==sha(repo/'LICENSE')
    assert files['tests/recipe_0.rs']==input_hashes['smoke.rs']
assert all(sha(base/n)==h for n,h in input_hashes.items())
# A changed owned fixture input must not pass its checked lock or mutate
# previously built emitted source or package. Restore only this own copy.
prior={p.relative_to(crate).as_posix():sha(p) for p in sorted(crate.rglob('*')) if p.is_file() and 'target' not in p.relative_to(crate).parts}
source=base/'gcd.wat';data=source.read_bytes(); package_before=sha(pkg)
try:
    source.write_bytes(data+b'\n')
    negative=run('changed-input-negative',[compiler,'build',base/'igata.toml','--locked'],expected=1)
    assert 'lock' in negative.lower() or 'digest' in negative.lower(),negative
    assert prior=={p.relative_to(crate).as_posix():sha(p) for p in sorted(crate.rglob('*')) if p.is_file() and 'target' not in p.relative_to(crate).parts}
    assert sha(pkg)==package_before
finally:
    source.write_bytes(data)
assert all(sha(base/n)==h for n,h in input_hashes.items())
e={'status':'verified_actual_locked_wat_fixture_test_package_sbom','scope':'Owned checked-in WAT fixture, native generated GCD 4096 input pairs, locked test and package, actual Wasm/API and minimal SBOM subject/lock/license identity. No signed attestation, publishing or complete transitive provenance.',
'compiler_sha256':sha(compiler),'inputs':input_hashes,'lock':lock,'wasm_sha256':sha(work/'guest.wasm'),'api_sha256':sha(work/'api.json'),
'sbom_sha256':sha(crate/'bom.cdx.json'),'package_sha256':sha(pkg),'package_members_sha256':files,'generated_tree':prior,'commands':execution,
'actual_test':{'passed':1,'failed':0,'cases':4096},'tampered_sbom_hash_rejected':True,'wrong_subject_digest_rejected':True,'changed_recipe_locked_input_rejected':True}
(root/'receipt.json').write_text(json.dumps(e,indent=2)+'\n')
print(json.dumps({k:v for k,v in e.items() if k not in ('package_members_sha256','generated_tree')},separators=(',',':')))
