#!/usr/bin/env python3
"""Source projection synthetic only, not actual proof or compiler output."""
import json,importlib.util
from pathlib import Path
p=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location('projection',p/'overlay-erasure.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
old=b'synthetic preceding source\n{synthetic body bytes}';i=old.index(b'{')+1
new=old[:i]+m.PREFIX+old[i:];expected=m.sha(old);r=m.project(new,expected)
assert r['exact_ghost_prefix_count']==1 and r['erasure_matches_prior_observed_digest'] is True and r['erased_projection_sha256']==expected
assert r['old_artifact_read'] is r['old_projection_bytes_saved'] is False
for bad in (old,new+m.PREFIX,new.replace(b'body',b'changed body'),new.replace(b'proof {',b'proof { ')):
    assert m.project(bad,expected)['erasure_matches_prior_observed_digest'] is False
assert m.project(new)['erasure_matches_prior_observed_digest'] is False
print(json.dumps({'synthetic_only':True,'exact_projection_positive':True,'modified_missing_duplicate_prefix_and_wrong_expected_digest_rejected':5,'prior_actual_digest_pinned':m.PRIOR_ACTUAL_ADD_POSITIVE_SHA256,'actual_previous_artifact_read':False,'actual_new_overlay_generated':False,'actual_solver_executed':False},sort_keys=True))
