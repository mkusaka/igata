import hashlib,json,pathlib,subprocess,sys
p,root,compiler=map(pathlib.Path,sys.argv[1:])
sha=lambda b:hashlib.sha256(b).hexdigest()
raw=bytes.fromhex((root/'verification/typed_scalar_demo.wasm.hex').read_text());assert raw[:8]==b'\0asm\1\0\0\0'
def leb(i):
 v=0;k=0
 while True:
  b=raw[i];i+=1;v|=(b&127)<<k;k+=7
  if b<128:return v,i
  assert k<=35
i=8;exports={};ranges=[]
while i<len(raw):
 kind=raw[i];length,i=leb(i+1);end=i+length;assert end<=len(raw)
 if kind==2:raise RuntimeError('fixture unexpectedly imports')
 if kind==7:
  n,i=leb(i)
  for _ in range(n):
   size,i=leb(i);name=raw[i:i+size].decode();i+=size;assert raw[i]==0;idx,i=leb(i+1);exports[name]=idx
  assert i==end
 if kind==10:
  n,i=leb(i)
  for _ in range(n):
   size,i=leb(i);ranges.append((i,i+size));i+=size
  assert i==end
 i=end
source=p/'alias.wasm';source.write_bytes(raw)
out=p/'alias-fixture'
args=[str(compiler),'compile',str(source),'-o',str(out),'--entry','CmpAlpha','--entry','CmpBeta','--debug-map']
r=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=60);(p/'alias.log').write_bytes(r.stdout);assert r.returncode==0
m=json.loads((out/'functions.json').read_text());assert [(x['source_start'],x['source_end'])for x in m]==ranges
assert [x['index']for x in m]==list(range(len(ranges)))
a,b=exports['CmpAlpha'],exports['CmpBeta'];assert a!=b
assert m[a]['emitted']==a and m[b]['emitted']==a
assert raw[ranges[a][0]:ranges[a][1]]==raw[ranges[b][0]:ranges[b][1]]
assert all(x['emitted'] is None for x in m if x['index'] not in (a,b))
lib=(out/'src/lib.rs').read_text().split('fn export(name:&str)->Option<usize>{match name{')[1].split('_=>None')[0]
assert lib.strip().splitlines()==[f'"CmpAlpha"=>Some({a}),',f'"CmpBeta"=>Some({b}),']
d={'status':'verified_actual_distinct_export_indices_shared_body_alias','input_wasm_sha256':sha(raw),'debug_map_sha256':sha((out/'functions.json').read_bytes()),'compiler_sha256':sha(compiler.read_bytes()),'export_indices':{'CmpAlpha':a,'CmpBeta':b},'canonical_emitted_index':a,'source_body_ranges':{str(x):list(ranges[x])for x in (a,b)},'body_sha256':sha(raw[ranges[a][0]:ranges[a][1]]),'other_bodies_omitted':len(m)-2,'log_sha256':sha(r.stdout),'exit':0}
(p/'alias-receipt.json').write_text(json.dumps(d,indent=2)+'\n')
print(d)
