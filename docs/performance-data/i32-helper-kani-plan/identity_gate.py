"""Exact candidate/negative-map identity validation; no checkout or tooling."""
import base64, hashlib, json
PINS_SHA='a234c4837dce372637f44716f7cce17cd4db3f54ae904d43e2a652d0958e28ba'
B64_SHA='86304ae222e6665cc088b137f70221911e1613994f1d78a15a91dfb24a875ab2'
RESIDUAL_SHA='5aa4c84c7d40aea5708086012550388bb7d86a68a045ab45fb561b55c8e59ad6'
PATCH_SHA='1b7343cccaf9b640a52bbb85973f61f9f789ba6c74a7dd310a469cbc739bddd0'
NEGATIVE_SHA='09bf45236a98ecd40a2046ba263d2dbe9593732271752d096c083d799071a4d3'
CANDIDATE='fbedfd356fcd6b3c8da325a58c6e0d7cc2bc6a43889e43289119d11ec2b576d0'
BASE='11a0dc7f72857f52fcef4956f937b55cbff9bb74cfd7cadb103689e26cebccba'
PATCH_MAP={'candidate.patch':PATCH_SHA,'negative.patch':NEGATIVE_SHA}
sha=lambda raw:hashlib.sha256(raw).hexdigest()
def need(v,reason):
    if not v:raise ValueError(reason)
def check_parsed(pins,prior,encoded):
    need(pins.get('patch_sha256')==PATCH_MAP,'exact_patch_map')
    need(pins.get('candidate_tree')==CANDIDATE and pins.get('remote_baseline')==BASE,'exact_candidate_baseline')
    need(prior.get('status')=='actual_isolated_residual_8_proof_6_ordinary_complete_not_adopted' and prior.get('source_identity',{}).get('candidate_tree')==CANDIDATE and prior.get('ordinary_total')==4300 and prior.get('candidate_adopted') is False,'exact_prior_accepted_scope')
    b=base64.b64decode(encoded.strip(),validate=True);need(sha(b)==PATCH_MAP['candidate.patch'],'decoded_candidate_patch_sha')
    return b

def validate_materials(control):
    material=control/'docs/performance-data/i32-helper-residual-plan';prior=control/'docs/verification-evidence/i32-helper-residual-8-6-actual-success.json'
    p=(material/'source-pins.json').read_bytes();e=(material/'candidate.patch.b64').read_bytes();q=prior.read_bytes()
    need(sha(p)==PINS_SHA,'source_pins_bytes');need(sha(e)==B64_SHA,'encoded_patch_bytes');need(sha(q)==RESIDUAL_SHA,'prior_receipt_bytes')
    pins=json.loads(p);old=json.loads(q);decoded=check_parsed(pins,old,e)
    return pins,decoded
