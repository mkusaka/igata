#!/usr/bin/env python3
"""Strict source-shape and ordinary receipt gates for one benign mock-host case."""
import hashlib
import json
import re
import tomllib

WAT_SHA = 'df7b668475476171bff957191c8e4e0c0d834f2d21727715a3f2817ed4e41fa8'
CONSUMER_SHA = 'adb22eac4a7278baa7493ce4c548a2a180eb407b37550296a6d36e102e43355f'
WASI_SHA = '0d641a9b880cb2fdff605200c4e6640eaf7310927e9a8344b14e0644faf63653'
EXPECTED_STDOUT = b'IGATA_WASI_MOCK_COMPOSITION a=76,14,76,9 b=0,14,0,9 c=76,14,76,9\n'
IMPORTS = [('clock_time_get', ['i32','i64','i32']), ('random_get',['i32','i32'])]
EXPORTS = [('clock_probe',2),('random_probe',3)]

def need(ok,reason):
    if not ok:
        raise ValueError(reason)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def unique(pairs):
    obj=dict(pairs)
    need(len(obj)==len(pairs),'duplicate_json_key')
    return obj

def parse_json(data):
    return json.loads(data,object_pairs_hook=unique)

def source_identity(wat,consumer):
    need(type(wat) is bytes and len(wat)==421 and sha(wat)==WAT_SHA,'fixture_identity')
    need(type(consumer) is bytes and len(consumer)==2477 and sha(consumer)==CONSUMER_SHA,'consumer_identity')

def source_body(parts,index):
    head=re.compile(r'\bpub fn f'+str(index)+r'\(rt:&mut Runtime,x:&mut \[u64\],hi:&mut \[u64\],mut pc:usize,base:usize\)->Result<Step,Trap>\{')
    matches=[(part,m) for part in parts for m in head.finditer(part)]
    need(len(matches)==1,'dispatcher_identity')
    part,m=matches[0]
    # This fixed tiny dispatcher has no string or comment literals. Do not
    # treat unexpected source formatting as successful or infer missing code.
    depth=1
    for i in range(m.end(),len(part)):
        if part[i]=='{':
            depth+=1
        elif part[i]=='}':
            depth-=1
            if depth==0:
                return part[m.end():i]
    raise ValueError('dispatcher_braces')

def generated_shape(files, wasi_sha=WASI_SHA):
    need(type(files) is dict and len(files)<=64 and all(type(v) is bytes for v in files.values()),'generated_inventory')
    need({'.igata-generated','Cargo.toml','functions.json','src/lib.rs','src/wasi.rs','src/runtime.rs','src/gc.rs'}<=set(files),'generated_required_files')
    need(all(k in ('.igata-generated','Cargo.toml','functions.json') or re.fullmatch(r'src/[A-Za-z0-9_]+\.rs',k) for k in files),'generated_path_shape')
    need('src/main.rs' not in files and 'Cargo.lock' not in files and files['.igata-generated']==b'1\n','fresh_guest')
    need(sha(files['src/wasi.rs'])==wasi_sha,'embedded_wasi_identity')
    manifest=tomllib.loads(files['Cargo.toml'].decode('utf-8'))
    need(set(manifest)=={'package','workspace','features','profile'} and
         manifest['package']=={'name':'igata-guest','version':'0.1.0','edition':'2024'} and
         manifest['workspace']=={} and manifest['features']=={'native-simd':[]} and
         manifest['profile']=={'release':{'opt-level':3}},'unsharded_manifest')
    root=files['src/lib.rs'].decode('utf-8')
    need(root.count('const HOST_NEEDS_MEMORY:bool=true;')==1,'host_memory_path')
    import_lines=re.findall(r'(?m)^host\.validate_import\([^\n]+\)\?;$',root)
    expected=[f'host.validate_import("wasi_snapshot_preview1","{name}",&{json.dumps(params)},&["i32"])?;' for name,params in IMPORTS]
    need(import_lines==expected,'host_import_shape')
    mm=re.findall(r'(?ms)^fn export\(name:&str\)->Option<usize>\{match name\{\n(.*?)^_=>None\}\}',root)
    need(len(mm)==1 and mm[0].splitlines()==[f'"{k}"=>Some({i}),' for k,i in EXPORTS],'export_map')
    for name,i in EXPORTS:
        expected_wrapper=f'#[allow(non_snake_case)] pub fn export_{name}(&mut self)->Result<i32,Trap>{{let v=self.execute({i},&[])?;Ok(v[0] as i32)}}'
        need(root.count(expected_wrapper)==1,'typed_wrapper')
    ff=re.findall(r'(?ms)^static FUNCS:&\[Func\]=&\[\n(.*?)^\];',root)
    need(len(ff)==1,'function_table')
    rows=ff[0].splitlines()
    need(len(rows)==4,'function_count')
    for i,(name,params) in enumerate(IMPORTS):
        n=len(params)
        expected_row=f'Func{{vector_params:&[],vectors:&[],vector_abi:false,params:{n},results:1,slots:{n},code:None,import:Some(("wasi_snapshot_preview1","{name}"))}},'
        need(rows[i]==expected_row,'import_function_metadata')
    for i in (2,3):
        m=re.fullmatch(r'Func::scalar\(0,1,([1-9][0-9]?),Some\(f'+str(i)+r'\)\),',rows[i])
        need(m is not None and int(m[1])<=64,'defined_function_metadata')
    debug=parse_json(files['functions.json'])
    need(type(debug) is list and len(debug)==2,'debug_map')
    end=0
    for row,i in zip(debug,(2,3)):
        need(type(row) is dict and set(row)=={'index','source_start','source_end','emitted'} and
             type(row['index']) is int and type(row['emitted']) is int and row['index']==row['emitted']==i and
             type(row['source_start']) is int and type(row['source_end']) is int and
             end<=row['source_start']<row['source_end'],'debug_identity')
        end=row['source_end']
    parts=[v.decode('utf-8') for k,v in sorted(files.items()) if re.fullmatch(r'src/part[0-9]+\.rs',k)]
    need(len(parts)>=1,'dispatcher_source_parts')
    for idx,callee,resume,charge in ((2,0,4,4),(3,1,3,3)):
        body=source_body(parts,idx)
        need(re.findall(r'rt\.tick\((\d+)\)\?;',body)==[str(charge),'1'],'dispatcher_metering_shape')
        need(re.findall(r'Step::Call\((\d+),(\d+),(\d+)\)',body)==[(str(callee),'0',str(resume))] and
             body.count('Step::Return')==1,'dispatcher_target_shape')
    return {'imports':2,'exports':2,'defined_dispatchers':2,'expected_costs':[6,5]}

def metadata_gate(raw, guest):
    doc=parse_json(raw)
    packages=doc.get('packages')
    need(type(packages) is list and len(packages)==1,'ordinary_package_count')
    pkg=packages[0]
    need(pkg.get('name')=='igata-guest' and pkg.get('version')=='0.1.0' and
         pkg.get('edition')=='2024' and pkg.get('dependencies')==[] and
         pkg.get('manifest_path')==guest+'/Cargo.toml','ordinary_package_identity')
    targets=pkg.get('targets')
    need(type(targets) is list and len(targets)==2,'ordinary_target_count')
    expected={(('lib',),'igata_guest',guest+'/src/lib.rs'),(('bin',),'igata-guest',guest+'/src/main.rs')}
    need(set((tuple(t['kind']),t['name'],t['src_path']) for t in targets)==expected,'ordinary_target_identity')
    resolve=doc.get('resolve')
    need(type(resolve) is dict and resolve.get('root')==pkg['id'] and
         type(resolve.get('nodes')) is list and len(resolve['nodes'])==1,'ordinary_graph')
    node=resolve['nodes'][0]
    need(node.get('id')==pkg['id'] and node.get('dependencies')==[] and node.get('deps')==[],'ordinary_graph_dependencies')
    need(doc.get('workspace_members')==[pkg['id']],'ordinary_workspace')
    return {'packages':1,'targets':2,'dependencies':0}

def build_gate(raw,exe):
    rows=[]
    for line in raw.splitlines():
        value=parse_json(line)
        if type(value) is dict and value.get('reason')=='compiler-artifact' and value.get('executable') is not None:
            rows.append(value)
    need(len(rows)==1,'fresh_ordinary_artifact_count')
    row=rows[0]
    need(row.get('executable')==exe and row.get('fresh') is False and
         row.get('target',{}).get('kind')==['bin'] and row.get('target',{}).get('name')=='igata-guest','fresh_ordinary_artifact_identity')

def outcome(code,stdout,stderr):
    need(type(code) is int and code==0 and stdout==EXPECTED_STDOUT and stderr==b'','exact_six_call_outcome')
    return {'status':'ordinary_exact_mock_composition_pass','actual_calls':6,'instances':3,
            'errno':[[76,76],[0,0],[76,76]],'observed_fuel':[[14,9],[14,9],[14,9]]}

def self_test():
    # Deliberately synthetic generated source fixture, with no guest execution.
    fake_wasi=b'synthetic wasi bytes'
    root='const HOST_NEEDS_MEMORY:bool=true;\nfn export(name:&str)->Option<usize>{match name{\n'
    root+=''.join(f'"{k}"=>Some({i}),\n' for k,i in EXPORTS)+'_=>None}}\n'
    for name,params in IMPORTS:
        root+=f'host.validate_import("wasi_snapshot_preview1","{name}",&{json.dumps(params)},&["i32"])?;\n'
    for name,i in EXPORTS:
        root+=f'#[allow(non_snake_case)] pub fn export_{name}(&mut self)->Result<i32,Trap>{{let v=self.execute({i},&[])?;Ok(v[0] as i32)}}\n'
    root+='static FUNCS:&[Func]=&[\n'
    for name,params in IMPORTS:
        n=len(params)
        root+=f'Func{{vector_params:&[],vectors:&[],vector_abi:false,params:{n},results:1,slots:{n},code:None,import:Some(("wasi_snapshot_preview1","{name}"))}},\n'
    root+='Func::scalar(0,1,3,Some(f2)),\nFunc::scalar(0,1,2,Some(f3)),\n];\n'
    part=''
    for idx,callee,resume,charge in ((2,0,4,4),(3,1,3,3)):
        part+=f'pub fn f{idx}(rt:&mut Runtime,x:&mut [u64],hi:&mut [u64],mut pc:usize,base:usize)->Result<Step,Trap>{{rt.tick({charge})?;Step::Call({callee},0,{resume});rt.tick(1)?;Step::Return}}\n'
    files={'.igata-generated':b'1\n','Cargo.toml':b'[package]\nname="igata-guest"\nversion="0.1.0"\nedition="2024"\n[workspace]\n[features]\nnative-simd=[]\n[profile.release]\nopt-level=3\n',
           'functions.json':b'[{"index":2,"source_start":20,"source_end":30,"emitted":2},{"index":3,"source_start":31,"source_end":40,"emitted":3}]',
           'src/lib.rs':root.encode(),'src/runtime.rs':b'', 'src/gc.rs':b'', 'src/wasi.rs':fake_wasi,'src/part0.rs':part.encode()}
    assert generated_shape(files,sha(fake_wasi))['imports']==2
    guest='/synthetic/guest'
    pkg={'name':'igata-guest','version':'0.1.0','edition':'2024','dependencies':[],'manifest_path':guest+'/Cargo.toml','id':'synthetic',
         'targets':[{'kind':['lib'],'name':'igata_guest','src_path':guest+'/src/lib.rs'},{'kind':['bin'],'name':'igata-guest','src_path':guest+'/src/main.rs'}]}
    doc={'packages':[pkg],'resolve':{'root':'synthetic','nodes':[{'id':'synthetic','deps':[],'dependencies':[]}]},'workspace_members':['synthetic']}
    enc=lambda v:json.dumps(v).encode()
    assert metadata_gate(enc(doc),guest)['packages']==1
    exe='/synthetic/target/release/igata-guest'
    row={'reason':'compiler-artifact','fresh':False,'executable':exe,'target':{'kind':['bin'],'name':'igata-guest'}}
    build_gate(enc(row),exe)
    assert outcome(0,EXPECTED_STDOUT,b'')['actual_calls']==6
    refusals=0
    def no(fn):
        nonlocal refusals
        try:
            fn()
        except (ValueError,TypeError,KeyError,UnicodeError):
            refusals+=1
        else:
            raise AssertionError('adverse_control_accepted')
    for mutant in (
        {**files,'src/main.rs':b'x'}, {**files,'src/unexpected.txt':b'x'},
        {k:v for k,v in files.items() if k!='src/wasi.rs'},
        {**files,'.igata-generated':b'2\n'},
        {**files,'src/wasi.rs':b'changed'},
        {**files,'src/lib.rs':files['src/lib.rs'].replace(b'HOST_NEEDS_MEMORY:bool=true',b'HOST_NEEDS_MEMORY:bool=false')},
        {**files,'src/lib.rs':files['src/lib.rs'].replace(b'clock_time_get',b'clock_res_get')},
        {**files,'src/lib.rs':files['src/lib.rs'].replace(b'Some(f3)',b'Some(f2)')},
        {**files,'src/lib.rs':files['src/lib.rs'].replace(b'"clock_probe"=>Some(2)',b'"clock_probe"=>Some(3)')},
        {**files,'src/part0.rs':files['src/part0.rs'].replace(b'Step::Call(0,0,4)',b'Step::Call(1,0,4)')},
        {**files,'src/part0.rs':files['src/part0.rs'].replace(b'rt.tick(4)',b'rt.tick(5)')},
        {**files,'functions.json':files['functions.json'].replace(b'"emitted":3',b'"emitted":2')},
        {**files,'Cargo.toml':files['Cargo.toml']+b'\n[dependencies]\nother="1"\n'},
    ):
        no(lambda:generated_shape(mutant,sha(fake_wasi)))
    for mutant in ({**doc,'packages':[pkg,pkg]}, {**doc,'resolve':None},
                   {**doc,'packages':[{**pkg,'dependencies':['other']}]},
                   {**doc,'workspace_members':[]}):
        no(lambda:metadata_gate(enc(mutant),guest))
    for mutant in ({**row,'fresh':True},{**row,'executable':None},{**row,'executable':'/synthetic/other'}):
        no(lambda:build_gate(enc(mutant),exe))
    no(lambda:build_gate(enc(row)+b'\n'+enc(row),exe))
    for code,out,err in ((1,EXPECTED_STDOUT,b''),(0,b'',b''),(0,EXPECTED_STDOUT*2,b''),
                         (0,EXPECTED_STDOUT.replace(b'76,14',b'0,14'),b''),(0,EXPECTED_STDOUT,b'other')):
        no(lambda:outcome(code,out,err))
    return {'synthetic_accepts':4,'synthetic_refusals':refusals,'actual_calls':0,'compiler_invocations':0}
