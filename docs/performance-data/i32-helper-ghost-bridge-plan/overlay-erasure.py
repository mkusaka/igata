#!/usr/bin/env python3
"""Bind a future freshly generated proof overlay to the prior observed digest, without reading that earlier artifact."""
import argparse,hashlib,json
from pathlib import Path
PREFIX=b"""let ghost left = x@[0];
let ghost right = x@[1];
proof {
    lemma_raw_slot_i32(left);
    lemma_raw_slot_i32(right);
}
"""
PRIOR_ACTUAL_ADD_POSITIVE_SHA256='c3ba5b0551ef72cac32ff2321688856e6f098c3ff6cbaaed68c898f65fee9218'
def sha(data):return hashlib.sha256(data).hexdigest()
def project(data,expected=PRIOR_ACTUAL_ADD_POSITIVE_SHA256):
    count=data.count(PREFIX);erased=None
    if count==1:erased=sha(data.replace(PREFIX,b'',1))
    return {'fresh_actual_overlay_sha256':sha(data),'exact_ghost_prefix_count':count,'erased_projection_sha256':erased,
            'prior_observed_actual_overlay_sha256':expected,'erasure_matches_prior_observed_digest':erased==expected and count==1,
            'old_artifact_read':False,'old_projection_bytes_saved':False}
def main():
    p=argparse.ArgumentParser();p.add_argument('--fresh-source',type=Path,required=True);a=p.parse_args()
    assert a.fresh_source.is_file() and not a.fresh_source.is_symlink() and a.fresh_source.stat().st_size<=25*1024**2
    print(json.dumps(project(a.fresh_source.read_bytes()),sort_keys=True,separators=(',',':')),flush=True)
if __name__=='__main__':main()
