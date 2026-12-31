import argparse,hashlib,json,pathlib,re,stat,subprocess
P=pathlib.Path
def sha(s):return hashlib.sha256(s).hexdigest()
def sha_file(f):return sha(f.read_bytes())
p=argparse.ArgumentParser()
for k in ('compiler','inputs','full-scratch','source','scratch'):p.add_argument('--'+k,type=P,required=True)
p.add_argument('--remote',required=True);p.add_argument('--historical-receipt',type=P,required=True)
a=p.parse_args()
out=a.scratch
prior=json.loads((a.full_scratch/'receipt.json').read_text())
assert prior['status']=='verified_generation_determinism_and_incremental_publication'
assert sha_file(a.compiler)==prior['compiler_binary_sha256']
listing=subprocess.check_output(['git','-C',str(a.source),'ls-tree','-r','-z','HEAD','--',*prior['compiler_inputs']['paths']])
assert sha(listing)==prior['compiler_inputs']['git_ls_tree_sha256']
pinned_receipt=a.historical_receipt
assert sha_file(pinned_receipt)=='284f464ff0bac5a25fafce9026b710028749509be282d4830f76dc5925fd8983'
entries={}
for line in pinned_receipt.read_text().splitlines():
 row=json.loads(line)
 if row['scope']!='entry-filtered':continue
 n=row['workload']+'.wasm';assert row['input_wasm_sha256']==prior['fixtures'][n]['wasm_sha256']
 args=row['compile_args'];assert len(args)%2==0 and args[::2]==['--entry']*(len(args)//2)
 entries[n]=args[1::2]
assert set(entries)==set(prior['fixtures'])
# Independent binary section reader; no dependency on Igata metadata/parser.
def leb(b,j,width=32):
 n=0
 for i in range((width+6)//7):
  z=b[j];j+=1;n|=(z&127)<<(7*i)
  if z<128:
   assert n<2**width
   return n,j
 raise ValueError('invalid unsigned LEB')
def name(b,j):
 n,j=leb(b,j);end=j+n;assert end<=len(b)
 return b[j:end].decode('utf-8'),end
def valtype(b,j):
 t=b[j];j+=1
 if t in (0x63,0x64):
  for _ in range(5):
   z=b[j];j+=1
   if z<128:return j
  raise ValueError('unsupported reference heap encoding')
 assert t in (0x7f,0x7e,0x7d,0x7c,0x7b,0x70,0x6f),'unsupported valtype in admitted pinned imports'
 return j
def limits(b,j):
 flags,j=leb(b,j);assert flags&~7==0
 width=64 if flags&4 else 32
 _,j=leb(b,j,width)
 if flags&1:_,j=leb(b,j,width)
 return j
def decode(b):
 assert b[:8]==b'\0asm\1\0\0\0'
 j=8;code=[];exports={};imports=0
 while j<len(b):
  ident=b[j];j+=1;n,j=leb(b,j);end=j+n;assert end<=len(b)
  if ident==2:
   count,j=leb(b,j)
   for _ in range(count):
    _,j=name(b,j);_,j=name(b,j);kind=b[j];j+=1
    if kind==0:_,j=leb(b,j);imports+=1
    elif kind==1:j=limits(b,valtype(b,j))
    elif kind==2:j=limits(b,j)
    elif kind==3:j=valtype(b,j);assert b[j] in (0,1);j+=1
    elif kind==4:assert b[j]==0;j+=1;_,j=leb(b,j)
    else:raise ValueError('unknown import kind')
   assert j==end
  elif ident==7:
   count,j=leb(b,j)
   for _ in range(count):
    k,j=name(b,j);kind=b[j];j+=1;idx,j=leb(b,j)
    if kind==0:assert k not in exports;exports[k]=idx
   assert j==end
  elif ident==10:
   count,j=leb(b,j)
   for _ in range(count):
    length,j=leb(b,j);stop=j+length
    assert j<stop<=end
    code.append((j,stop));j=stop
   assert j==end
  j=end
 assert code and exports
 return imports,exports,code
def generated_exports(root):
 src=(root/'src/lib.rs').read_text()
 begin='fn export(name:&str)->Option<usize>{match name{'
 lines=src.split(begin,1)[1].splitlines()
 result={}
 for line in lines:
  if line.strip()=='':continue
  if line.startswith('_=>None'):break
  m=re.fullmatch(r'"([^"\\]+)"=>Some\((\d+)\),',line)
  assert m is not None,line[:100]
  k,n=m.groups();assert k not in result;result[k]=int(n)
 assert result
 return result
def tree(root):
 d={}
 for f in sorted(root.rglob('*')):
  if f.is_dir():continue
  st=f.lstat();assert stat.S_ISREG(st.st_mode)
  d[f.relative_to(root).as_posix()]=[sha_file(f),st.st_size,stat.S_IMODE(st.st_mode),st.st_mtime_ns]
 return d
def digest(tree):return sha(json.dumps({n:r[:3] for n,r in tree.items()},separators=(',',':'),sort_keys=True).encode())
def execute(name,argv,expect=0):
 r=subprocess.run([str(a.compiler),*map(str,argv)],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=60)
 (out/(name+'.log')).write_bytes(r.stdout)
 assert r.returncode==expect,(name,r.returncode)
 return sha(r.stdout)
receipt={'status':'unverified','source_revision':a.remote,'tested_local_tree':subprocess.check_output(['git','-C',str(a.source),'rev-parse','HEAD^{tree}'],text=True).strip(),
 'compiler_sha256':prior['compiler_binary_sha256'],'compiler_input_blob_sha256':prior['compiler_inputs']['git_ls_tree_sha256'],
 'prior_full_receipt_sha256':sha_file(a.full_scratch/'receipt.json'),
 'pinned_historical_entry_arguments_sha256':sha_file(pinned_receipt),
 'scope':'fixed five binary Wasm selected-export generation and exact original code-body byte-offset map; no source-level DWARF/debug reconstruction, complete reachability proof, generated guest execution or performance measurement',
 'fixtures':{}}
def save():(out/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n')
try:
 for n,selected in entries.items():
  f=a.inputs/n;raw=f.read_bytes();ref=prior['fixtures'][n]
  assert sha(raw)==ref['wasm_sha256']
  imports,exports,ranges=decode(raw)
  baseline=a.full_scratch/n.removesuffix('.wasm')
  full=tree(baseline)
  assert digest(full)==ref['runs'][0]['tree_sha256']
  full_exports=generated_exports(baseline);assert full_exports==exports
  expected={k:exports[k] for k in selected}
  dir=out/n.removesuffix('.wasm');args=['compile',f,'-o',dir,'--debug-map',*sum((['--entry',k] for k in selected),[])]
  first=execute(n+'-filtered',args);t=tree(dir)
  filtered=generated_exports(dir);assert filtered==expected
  records=json.loads((dir/'functions.json').read_text())
  assert len(records)==len(ranges)
  assert [x['index'] for x in records]==list(range(imports,imports+len(ranges)))
  assert [(x['source_start'],x['source_end']) for x in records]==ranges
  by={x['index']:x for x in records}
  aliases=0;retained=0
  for x in records:
   target=x['emitted']
   if target is None:continue
   retained+=1
   assert target in by and by[target]['emitted']==target and target<=x['index']
   if target!=x['index']:
    aliases+=1;y=by[target];assert raw[x['source_start']:x['source_end']]==raw[y['source_start']:y['source_end']]
  for i in expected.values():
   assert i<imports or by[i]['emitted'] is not None
  repeat=execute(n+'-repeat',[*args,'--jobs','4'])
  assert tree(dir)==t
  rs=sum(x[1] for k,x in t.items() if k.endswith('.rs'))
  assert rs<ref['generated_rust_aggregate']['rs_total_bytes']
  receipt['fixtures'][n]={'wasm_sha256':sha(raw),'selected_exports_original_indices':expected,'full_function_exports':len(exports),'excluded_function_exports':len(exports)-len(expected),
   'import_function_count':imports,'code_body_count':len(ranges),'retained_body_count':retained,'omitted_body_count':len(ranges)-retained,'dedup_alias_count':aliases,'alias_source_body_bytes_identical':True,
   'all_debug_body_ranges_exact':True,'functions_json_sha256':sha_file(dir/'functions.json'),'filtered_tree_sha256':digest(t),'filtered_rust_bytes':rs,'full_rust_bytes':ref['generated_rust_aggregate']['rs_total_bytes'],'selected_tree_identical_on_repeat':True,'repeat_mtimes_identical':True,'actual_log_sha256':[first,repeat]}
  save();print(n,'selected',len(expected),'bodies',len(ranges),'retained',retained,'aliases',aliases,'Rust bytes',rs,flush=True)
 # Unavailable textual export cannot change the valid preceding result.
 f=a.inputs/'lua.wasm';dir=out/'lua';t=tree(dir);missing='__igata_nonexistent_test_export__';assert missing not in decode(f.read_bytes())[1]
 err=execute('missing-export',['compile',f,'-o',dir,'--debug-map','--entry',missing],1)
 assert tree(dir)==t
 receipt['negative_control']={'exit':1,'missing_export':missing,'prior_tree_unchanged':True,'prior_mtimes_unchanged':True,'log_sha256':err}
 receipt['actual_filtered_runs']=10;receipt['status']='verified_exact_filtered_generation_body_offsets'
finally:save()
