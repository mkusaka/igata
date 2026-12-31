#!/usr/bin/env python3
"""Replay two pre-import cross-pin refusals using original manifest bytes only.

Historical input: public typed_store_sidecar_evidence.json. No producer binary
or proof package is installed, generated, loaded, imported or linked here.
"""
import hashlib,json,pathlib,sys
sys.dont_write_bytecode=True
if not __debug__:raise RuntimeError('Python assertions must be enabled')
from consume_typed_store_sidecar import check_identity,require_hash

H=lambda b:hashlib.sha256(b).hexdigest()
PINS={'global':'bb5f2e0bf1840fc7789d8cc6a9683a657d3f39d13c203f889797a75bd6796c11','memory':'92de95a52ff81b90a13f8a2671cb38998fa4a716f469db5084fa88cb344d2024'}
def ordered(d,keys):
    keys=keys.split();assert set(keys)==set(d);return {k:d[k] for k in keys}
def restored(d):
    # Exact historical exporter and dataclass insertion order. The public
    # aggregate sorts keys; a differently serialized JSON is not identical.
    out=ordered(d,'schema function module dispatcher_index func_entry typed_export_wrapper_sha256 actual_dispatch_sha256 input_sha256 decoded_sha256 compiler_sha256 independent_semantics_sha256 proof_overlay_sha256 ordinary_generated_hashes proof_artifacts original_verified_receipt_sha256')
    one=lambda f:ordered(f,'index export kind arity slots body_sha256')
    out['function']=one(out['function'])
    m=out['module']=ordered(out['module'],'kind memory_min memory_max global_initial_i32 functions')
    m['functions']=[one(f) for f in m['functions']]
    out['ordinary_generated_hashes']=ordered(out['ordinary_generated_hashes'],'src/part0.rs src/runtime.rs src/lib.rs Cargo.toml')
    out['proof_artifacts']=ordered(out['proof_artifacts'],'igata_store_proof.vir libigata_store_proof.rlib typed_control_spec.vir libtyped_control_spec.rlib')
    return (json.dumps(out,indent=2)+'\n').encode()

class Manifest:
    name='identity.json'
    def __init__(self,raw):self.raw=raw;self.events=[]
    def is_file(self):self.events.append('is_file');return True
    def is_symlink(self):self.events.append('is_symlink');return False
    def read_bytes(self):self.events.append('read_identity_bytes');return self.raw

class Package:
    def __init__(self,f):self.file=f;self.lookups=[]
    def __truediv__(self,n):
        self.lookups.append(n)
        if n!='identity.json':raise AssertionError('advanced past manifest boundary')
        return self.file

class Unavailable:
    def __getattr__(self,_):raise AssertionError('advanced past manifest boundary')
    def __truediv__(self,_):raise AssertionError('advanced past manifest boundary')

def replay(root):
    # This control is intentionally incapable of invoking any external process.
    def deny_process(event,args):
        if event in ('subprocess.Popen','os.system','os.posix_spawn','os.fork','os.exec','socket.connect'):
            raise AssertionError('external execution forbidden for manifest-only control')
    sys.addaudithook(deny_process)
    read=lambda n:(root/n).read_bytes()
    srcids={n:H(read(n)) for n in ['consume_typed_store_sidecar.py','typed_store_sidecar_evidence.json','export_typed_store_sidecar.py','typed_store_wasm.py','verify_typed_scalar.py','verify_chain.py']}
    if srcids!=EXPECTED:raise ValueError('source/receipt identity differs')
    doc=json.loads(read('typed_store_sidecar_evidence.json'))
    assert set(doc['modules'])==set(PINS) and doc['status']=='actual_stateful_sidecar_export_and_source_free_consumer_both_verified'
    data={}
    for k,pin in PINS.items():
        m=doc['modules'][k];b=restored(m['identity']);assert m['identity_sha256']==H(b)==pin
        assert m['producer_reproof']['exit']==0 and m['consumer']['results']['positive']['exit']==0
        f=Manifest(b);require_hash(f,pin);assert f.events==['is_file','is_symlink','read_identity_bytes'];data[k]=b
    a,b=(doc['modules'][k]['identity'] for k in ('global','memory'))
    assert a['function']['export']==b['function']['export']=='Second' and a['function']['index']==b['function']['index']==1
    assert a['compiler_sha256']==b['compiler_sha256'] and a['ordinary_generated_hashes']['Cargo.toml']==b['ordinary_generated_hashes']['Cargo.toml'] and a['ordinary_generated_hashes']['src/runtime.rs']==b['ordinary_generated_hashes']['src/runtime.rs'] and a['independent_semantics_sha256']==b['independent_semantics_sha256']
    assert set(a['proof_artifacts'])==set(b['proof_artifacts']) and all(a['proof_artifacts'][n]==b['proof_artifacts'][n] for n in ('typed_control_spec.vir','libtyped_control_spec.rlib'))
    assert a['function']['arity']!=b['function']['arity'] and all(a['proof_artifacts'][n]!=b['proof_artifacts'][n] for n in ('igata_store_proof.vir','libigata_store_proof.rlib'))
    results=[]
    for actual,expected in [('global','memory'),('memory','global')]:
        f=Manifest(data[actual]);p=Package(f)
        try:check_identity(p,PINS[expected],Unavailable(),Unavailable())
        except RuntimeError as e:
            assert str(e)=='stateful sidecar identity mismatch: identity.json'
        else:raise AssertionError('cross-pin accepted')
        assert p.lookups==['identity.json'] and f.events==['is_file','is_symlink','read_identity_bytes']
        results.append({'actual_manifest':actual,'requested_pin':expected,'rejected_before_import':True,'expected_error':'stateful sidecar identity mismatch: identity.json','lookups':p.lookups,'operations':f.events})
    return {'schema':1,'scope':'actual pinned pre-import checker on restored genuine manifest bytes via read-only in-memory identity-file adapters; not a full-bundle/import/toolchain-compatibility run','source_sha256':srcids,'identity_sha256':PINS,'identity_bytes':{k:len(v) for k,v in data.items()},'own_pin_preflights':2,'cross_pin_results':results,'other_sidecar_or_guest_artifacts_opened':0,'solver_or_compiler_calls':0}
EXPECTED={"consume_typed_store_sidecar.py":"519b3343211884f2c02898e390c37616a562e20cfadc216553f7ddd44c80fac5","typed_store_sidecar_evidence.json":"eb152175344791e0fe7d16136b7c9a46f264aacc1bb14cd19094c0c27bc0ba13","export_typed_store_sidecar.py":"91327275d7e2238751ec5f04db7edbb71db077fce2ba37ab4ce999dddf385d0f","typed_store_wasm.py":"51d60619142275f7d2876dd8d5bb20da526524cbc39b75842c9a4ecc9adceb0c","verify_typed_scalar.py":"03b61155b8b36f285984caeeb85547b0f73a639f10d12c8c605faf4be15bd57f","verify_chain.py":"733c18ae728829c4d055a9443f28589dcdfcac5c62dbe17ce17323bc76e1dcec"}
if __name__=='__main__':print(json.dumps(replay(pathlib.Path(__file__).resolve().parent),sort_keys=True,indent=2))
