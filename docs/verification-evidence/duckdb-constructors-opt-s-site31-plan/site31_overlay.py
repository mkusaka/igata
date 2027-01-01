#!/usr/bin/env python3
"""Source-only narrow overlay of the previously exact localized oracle."""
import hashlib,re,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
LOCALIZED=ROOT/'docs/verification-evidence/duckdb-constructors-opt-s-localized-plan'
QUALIFIED=ROOT/'docs/verification-evidence/duckdb-site31-tiny-qualification-v2-plan'
sys.path.insert(0,str(LOCALIZED))
import instrument
ORIGINAL='202ed7ac0f6157853a7ea29db1c4c56274ca4755da460bf6e0cfdc304c8bd073'
OLD='cd98505d3981acd8958d632ce250fed53123035c43c4224f491a0dd9c2cb6604'
NEW='36cedc1afdf59281f862b503ff1704c780dce0a9818c49a92fbfe10db06a7d77'
HELPER='4a3d31e60e8843815bb01da846239ec006a2546c5f30fddc1ed654b20af59419'
EXPR=b'vm.invoke("__wasm_call_ctors", &[])'
OLD_SITE=b'igata_diagnostic_attempt!(31, igd, assert_eq!('+EXPR+b', Ok(vec![])))'
NEW_SITE=OLD_SITE.replace(EXPR,b'igata_site31_observe!('+EXPR+b')')
def sha(b):return hashlib.sha256(b).hexdigest()
def require(ok,why):
    if not ok:raise ValueError(why)
def once(s,old,new):
    require(s.count(old)==1,'unique_overlay_anchor')
    return s.replace(old,new,1)
def inventory(b):
    return (len(re.findall(rb'\b(?:assert|assert_eq)!\(',b)),b.count(b'.unwrap()'),
            len(re.findall(rb'\bpanic!\(',b)),b.count(EXPR))
def render(original):
    require(type(original) is bytes and sha(original)==ORIGINAL and len(original)==4491,'pinned_original_oracle')
    old,sites=instrument.render(original)  # existing renderer verifies old -> original erasure
    require(len(old)==9788 and sha(old)==OLD and inventory(old)==inventory(original)==(19,13,1),'pinned_old_localization')
    path=QUALIFIED/'site31-helper.rs';require(path.is_file() and not path.is_symlink(),'qualified_helper_file')
    helper=path.read_bytes()
    require(len(helper)==3127 and sha(helper)==HELPER,'actual_tiny_qualified_helper_identity')
    old_helper=(instrument.HELPER+'\n').encode()
    result=once(once(old,old_helper,old_helper+b'\n'+helper),OLD_SITE,NEW_SITE)
    require(once(once(result,old_helper+b'\n'+helper,old_helper),NEW_SITE,OLD_SITE)==old,'new_to_old_exact_erasure')
    require(len(result)==12939 and sha(result)==NEW and inventory(result)==(19,13,1),'pinned_new_overlay')
    return result,sites,{'original_sha256':ORIGINAL,'old_localized_sha256':OLD,'new_localized_sha256':NEW,'shared_helper_sha256':HELPER,
                         'erasure_to_old_exact':True,'old_erasure_to_original_exact':True,'assertions':19,'unwraps':13,'panic':1,'constructor_invokes':1}
