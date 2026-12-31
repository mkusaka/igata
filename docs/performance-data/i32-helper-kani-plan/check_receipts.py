"""Replay exact original Kani result parser on every actual recorded case."""
from __future__ import annotations
import hashlib,json,pathlib,sys,re,importlib.util
SOURCE='a22e54cc0bcf65bb2d0d661719534a9c668d86b2be9723baef53c2644cb27720'
LITERAL='1f9be24a7975671d27045da4da0e77985d5705eb54369f6d677100560b981e80'
CLOSURE='dc665dcb317b273208545329aea7badb2ce1eb170a374064b3183832bc198e3c'
SAME=('positive','wrong_index','wrong_word_alias','wrong_term_alias')
TERMINAL=('positive','left_subzero','signed_div_minus1','unsigned_rem_mask','wrong_shift_mask','multiply_one_wrong_side')
CHAIN=(('positive_prove_leaf',('igata_chain_leaf_identity',),None,0),('positive_prove_dispatch',('igata_chain_dispatch_outcome','igata_chain_unrelated_state'),None,4),('wrong_value_prove_leaf',('igata_chain_leaf_identity',),'igata_chain_leaf_identity',0),('wrong_fuel_prove_dispatch',('igata_chain_dispatch_outcome','igata_chain_unrelated_state'),'igata_chain_dispatch_outcome',4))
SAME_CANDIDATES={'positive.rs': '52c96df1a4500be8332b229f3d7f1ac7e76981a446a77fea9bc48fbf8ab47e72', 'wrong_index.rs': '54ad5b3864d71f3703fc90bf0b7c6944a0b0364c2562cdf20ff3dc95792c952e', 'wrong_word_alias.rs': '853fdb9e5792a6ce32164d00975fbaac2d8636304319438152ecedeb6703550e', 'wrong_term_alias.rs': 'a078ecf30beae3279245dc8037fbde7ce54302e382d5f7125841a49e148c420c'}
TERMINAL_CANDIDATES={'positive.rs': 'a0ef83140482002034086a9db7c0ea9f7be1496ec4ff130edcc6012919f739f1', 'left_subzero.rs': 'ee4ace4f870f094fabf2d67b22c8b5408459adce875982d6a6bd1cfa802c0636', 'signed_div_minus1.rs': '33eef86d2b020de04f93a61298603e322fb86cbb83220bed198bf59f7b46b55f', 'unsigned_rem_mask.rs': '1afc7f8a7acc42d27bcf3d524a21eead2cdee2db9fa1d4d770b58d5ade1a321d', 'wrong_shift_mask.rs': '75169c8c38270df1b70159f279a79ec88ceb4277c2b75cfdd2740aa92f8ac0a1', 'multiply_one_wrong_side.rs': '997ef1cb33aaa50b46f61605f1b023a792bd769e753bd84f53c779b0b8323996'}
HEX=re.compile(r'^[0-9a-f]{64}$')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def read(p):return json.loads(p.read_text())
def require(ok,why):
    if not ok:raise ValueError(why)
def exact_result(actual,expected):
    return all(actual.get(k)==v for k,v in expected.items())
def common(root,d,expected):
    require(d['status']=='bounded_model_check_passed' and re.search(r'\b0\.69\.0\b',d['kani_version']),'actual verifier status/version')
    require(set(d['candidates'])=={x+'.rs' for x in expected},'candidate set differs')
    for n,h in d['candidates'].items():require(HEX.fullmatch(h) and (root/n).is_file() and not (root/n).is_symlink() and sha(root/n)==h,'candidate identity differs')
def ordinary(root,d,names):
    require(set(d['ordinary'])==set(names),'ordinary wiring set differs')
    for n in names:
        v=d['ordinary'][n];bad=n!='positive';require(v['exit']==(101 if bad else 0) and v['expected_failure'] is bad and sha(root/(n+'.ordinary.log'))==v['log_sha256'],'ordinary exact wiring result differs')
def summarize(root,records,oracle,jobname,expected_labels,bad,covers,log):
    q=records[jobname];raw=(root/log).read_text();result=oracle(q['exit'],raw,expected_labels,bad,covers)
    require(exact_result(q,result),'raw Kani report differs from strict parsed result')
    return {k:result[k] for k in ('exit','properties','covers_satisfied','failures','log_sha256')}
def verify_same(root,rev,oracle):
    d=read(root/'optimizer_kani_evidence.json');common(root,d,SAME);require(d['source_pin']=={'commit':rev,'path':'src/lower/expressions.rs'} and d['source_sha256']==SOURCE and d['kani_covers_expected']==5 and set(d['runs'])==set(SAME) and d['ordinary_cases']==1296 and d['candidates']==SAME_CANDIDATES and d['actual_enum_sha256']=='3929343d4d0d99684dae95e42c28481d9ed1689232ae4895711c9c7d00fcf636' and d['actual_same_statement_sha256']=='08c16f464523d709b3294f4ca559db0b5bcf6112e61b4a7fc8ff5ec81821c25c','same-slot source identity/cases differ');ordinary(root,d,SAME)
    k='igata_optimizer_same_slot_predicate';cases={n:summarize(root,d['runs'],oracle,n,(k,),None if n=='positive' else k,5,n+'.kani.log') for n in SAME}
    return {'status':'actual_bounded_pass','aggregate_sha256':sha(root/'optimizer_kani_evidence.json'),'cases':cases,'source_sha256':SOURCE,'candidates':d['candidates'],'ordinary_cases':d['ordinary_cases']}
def verify_terminal(root,rev,width,oracle):
    p=root/f'optimizer_terminal_width{width}_kani_evidence.json';d=read(p);common(root,d,TERMINAL);require(d['width']==width and d['source_pin']=={'commit':rev,'path':'src/lower/expressions.rs'} and d['source_sha256']==SOURCE and d['literal_match_sha256']==LITERAL and d['closure_sha256']==CLOSURE and d['ordinary_cases_per_positive']==15360 and d['kani_covers_expected_per_width']==12 and set(d['runs'])==set(TERMINAL) and d['candidates']==TERMINAL_CANDIDATES,'terminal source/literal/width cases differ');ordinary(root,d,TERMINAL)
    k='igata_optimizer_terminal_literal';cases={}
    for n in TERMINAL:
        q=d['runs'][n];log=f'{n}.width{width}.kani.log';require(q['status']=='verified_expected_result' and q['width']==width and q['candidate_sha256']==d['candidates'][n+'.rs'] and q['raw_log_sha256']==sha(root/log) and q==read(root/f'{n}.width{width}.receipt.json'),'terminal raw/independent case receipt differs')
        cases[n]=summarize(root,d['runs'],oracle,n,(k,),None if n=='positive' else k,12,log)
    return {'status':'actual_bounded_pass','width':width,'aggregate_sha256':sha(p),'cases':cases,'source_sha256':SOURCE,'candidates':d['candidates'],'ordinary_cases':15360}
def verify_chain(root,rev,binary_sha,oracle):
    p=root/'kani_evidence.json';d=read(p);common(root,d,('positive','wrong_value','wrong_fuel'))
    require(d['source_revision']==rev and d['compiler_source_revision']==rev and d['compiler_sha256']==binary_sha and set(d['runs'])=={n for n,_,_,_ in CHAIN},'actual generated compiler/case identity differs')
    g=read(root/'generation.json');require(g['status']=='prepared_not_verified' and all(d[k]==g[k] for k in g if k!='status'),'generated root identity differs')
    for key,path in [('wat_sha256',root/'chain.wat'),('emitted_part_sha256',root/'guest/src/part0.rs'),('emitted_runtime_sha256',root/'guest/src/runtime.rs'),('emitted_manifest_sha256',root/'guest/Cargo.toml')]:require(d[key]==sha(path),'actual emitted file changed')
    cases={n:summarize(root,d['runs'],oracle,n,labels,bad,covers,n+'.log') for n,labels,bad,covers in CHAIN}
    return {'status':'actual_bounded_pass','aggregate_sha256':sha(p),'cases':cases,'compiler_sha256':binary_sha,'candidates':d['candidates'],'emitted_sha256':{k:d[k] for k in ('emitted_part_sha256','emitted_runtime_sha256','actual_leaf_sha256','actual_dispatch_sha256','actual_tick_sha256')}}
