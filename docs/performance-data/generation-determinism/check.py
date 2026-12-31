#!/usr/bin/env python3
"""Actual generation-only deterministic full-module and in-place mtime controls."""
import argparse, hashlib, json, pathlib, stat, subprocess, time
P=pathlib.Path
def sha(b):return hashlib.sha256(b).hexdigest()
def sha_file(f):
 with f.open('rb') as s:return hashlib.file_digest(s,'sha256').hexdigest()
p=argparse.ArgumentParser()
for name in ('compiler','inputs','scratch','old-repo','current-repo'):p.add_argument('--'+name,type=P,required=True)
p.add_argument('--remote',required=True)
a=p.parse_args()
out=a.scratch
pins={'mpy.wasm':('f87a79764e62a074a93660cf11a4de2be58354c900e1846b35fb61e7e89ad7b4',1117330),
 'qjs.wasm':('49ed7bdb93ea742dc492f46469159c05e7f7db78a603ed29e9bcb7fab87aada2',1151919),
 'graphviz.wasm':('7cc5b0a5f176aeaa69760ed5dc3282ceda2b1b04229b22de77bb0a5eab45578e',1507296),
 'sqlite3.wasm':('179b9ead9276152427a51ff88a9e670fb35a13ff432713f9fdf0a4788ecdb3b5',909466),
 'lua.wasm':('9234df235b3a8dd74a28a3c0443dd18128037bed13e01bb6667736cb8e74ebf8',520025)}
paths=['src','LICENSE','Cargo.toml','Cargo.lock','.cargo','build.rs','rust-toolchain.toml','rust-toolchain','recipes/sqlite-memory','recipes/lua','recipes/zlib']
built='611ac5bbb2ac7c6eb39e382db68a9971f06a4a8f87f0b3bbab6f88d885fa7d56'
def git(repo,*args): return subprocess.check_output(['git','-C',str(repo),*args])
original=git(a.old_repo,'ls-tree','-r','-z',built,'--',*paths)
current=git(a.current_repo,'ls-tree','-r','-z','HEAD','--',*paths)
assert original==current,'compiler inputs are not byte-identical git blobs'
compiler_sha=sha_file(a.compiler)
assert compiler_sha=='5f2a68f1b28e308f9def113b1bc53bf42b19a487e9f921fac42c4cfd34679cf0'
receipt={'status':'unverified','scope':'actual generated Rust full-module worker determinism and in-place unchanged artifact mtimes; no ordinary generated Cargo compile/runtime or timing benchmark','remote_revision':a.remote,
 'verified_local_tree':git(a.current_repo,'rev-parse','HEAD^{tree}').decode().strip(),
 'compiler_build_revision':built,'compiler_binary_sha256':compiler_sha,
 'compiler_inputs':{'git_ls_tree_sha256':sha(current),'selected_file_count':current.count(b'\0'),'paths':paths,'embedded_recipes_identical':True},
 'fixtures':{},'invalid_control':{}}
def preserve():
 (out/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n')
def tree(d):
 result={}
 for f in sorted(d.rglob('*')):
  st=f.lstat()
  if stat.S_ISDIR(st.st_mode):continue
  assert stat.S_ISREG(st.st_mode),str(f.relative_to(d))
  result[f.relative_to(d).as_posix()]=(sha_file(f),st.st_size,stat.S_IMODE(st.st_mode),st.st_mtime_ns)
 assert result
 return result
def content(files):
 return {name:x[:3] for name,x in files.items()}
def tree_digest(files):
 return sha(json.dumps(content(files),separators=(',',':'),sort_keys=True).encode())
def mintime_digest(files):
 return sha(json.dumps({n:x[3] for n,x in files.items()},separators=(',',':'),sort_keys=True).encode())
def execute(label,inp,dir,flags,expected=0):
 args=[str(a.compiler),'compile',str(inp),'-o',str(dir),*flags]
 log=out/(label+'.log')
 result=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=60)
 log.write_bytes(result.stdout)
 assert result.returncode==expected,label
 return {'exit':result.returncode,'args':flags,'log_sha256':sha(result.stdout)}
try:
 for name,(digest,n) in pins.items():
  f=a.inputs/name
  assert f.stat().st_size==n and sha_file(f)==digest,name
  dir=out/name.removesuffix('.wasm')
  sample={'wasm_sha256':digest,'wasm_bytes':n,'full_module':True,'runs':[]}
  receipt['fixtures'][name]=sample
  ref=None
  for label,flags in [('auto',[]),('jobs1',['--jobs','1']),('jobs4',['--jobs','4']),('jobs9',['--jobs','9']),('auto-repeat',[])]:
   run=execute(name+'-'+label,f,dir,flags)
   current=tree(dir)
   if ref is None: ref=current
   equal=content(current)==content(ref)
   unchanged_mtime=current==ref
   assert equal,(name,label,'content mismatch')
   assert unchanged_mtime,(name,label,'mtime mismatch')
   run.update(label=label,tree_sha256=tree_digest(current),mtime_sha256=mintime_digest(current),file_count=len(current),
              bytes=sum(x[1] for x in current.values()),identical_content_mode_size=True,identical_mtime=True,output_target_reused=label!='auto')
   sample['runs'].append(run);preserve()
  # Source-byte/pattern aggregate only; not an allocation or measured timing claim.
  counts={'rs_total_bytes':0,'part_rs_bytes':0,'other_rs_bytes':0,'patterns':{}}
  terms=[b'rt.tick(',b'check_leaf(',b'return Err(Trap::',b'pc=',b'match pc',b'fn f']
  counts['patterns']={x.decode():0 for x in terms}
  for file in dir.rglob('*.rs'):
   data=file.read_bytes();counts['rs_total_bytes']+=len(data);counts['part_rs_bytes' if file.name.startswith('part') else 'other_rs_bytes']+=len(data)
   for x in terms:counts['patterns'][x.decode()]+=data.count(x)
  sample['generated_rust_aggregate']=counts;preserve()
  print(name,len(ref),'files',tree_digest(ref),'all 5 runs same content/mode/size/mtime',flush=True)
 # Actual invalid dead bodies must be rejected in stable source order and leave
 # the previously emitted usable project untouched.
 good=out/'control-good.wat';bad=out/'control-bad.wat'
 good.write_text('(module (func (export "selected") (result i32) i32.const 42))\n')
 bad.write_text('(module (func (result i32) i64.const 1) (func (result i32) f32.const 0) (func (export "selected") (result i32) i32.const 42))\n')
 dest=out/'negative-control'
 execute('control-good',good,dest,['--entry','selected'])
 baseline=tree(dest);logs=[]
 for label,flags in [('auto',[]),('jobs1',['--jobs','1']),('jobs4',['--jobs','4']),('jobs9',['--jobs','9'])]:
  control=execute('control-bad-'+label,bad,dest,['--entry','selected',*flags],expected=1)
  log=(out/('control-bad-'+label+'.log')).read_bytes()
  logs.append(log)
  assert tree(dest)==baseline,(label,'invalid input altered existing output')
  control.update(label=label,existing_tree_sha256=tree_digest(baseline),unchanged_output_mtime=True)
  receipt['invalid_control'][label]=control;preserve()
 assert len(set(logs))==1,'different validation errors'
 assert b'expected i32' in logs[0] and b'found i64' in logs[0], 'wrong validation error'
 receipt['invalid_control_summary']={'earliest_invalid_body_type_error':True,'error_sha256':sha(logs[0]),'bad_source_sha256':sha_file(bad),'valid_source_sha256':sha_file(good),'all_outputs_unchanged':True}
 receipt['status']='verified_generation_determinism_and_incremental_publication'
 receipt['full_module_actual_runs']=sum(len(f['runs']) for f in receipt['fixtures'].values())
 receipt['in_place_repeats']=sum(len(f['runs'])-1 for f in receipt['fixtures'].values())
 print('actual generation checks',receipt['full_module_actual_runs'],'invalid controls',len(logs),flush=True)
finally:preserve()
