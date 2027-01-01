#!/usr/bin/env python3
"""Failure diagnostics only; never used to accept an obligation."""
import collections
import hashlib
import json
import re

MAX_RAW = 256 * 1024
MAX_NOTES = 64
MAX_NOTE = 8192
SUMMARY = re.compile(r'(?m)^verification results:: (\d+) verified, (\d+) errors$')
LOCATION = re.compile(r'(?m)^\s*--> ([^:\r\n]{1,300}):(\d+):(\d+)\s*$')
TIMING = re.compile(r'(?m)^(note: function body check (?:has been running for|finished in)) \d+ seconds?$')
TIMING_LOC = re.compile(r'(?m)^\s*--> wasm_semantics\.rs:(\d+):(\d+)\s*$')
TIMING_SOURCE = re.compile(r'(?m)^\s*(\d+) \| (.+)$')
TIMING_LINE = re.compile(r'\s*(?:\d+\s*\|.*|\|\s*\^*\s*|-->.*|reporting errors as they are discovered \(they may not be in source order\))?')
KIND = {
    'note: automatically chose triggers for this expression:': 'automatic_trigger_exact',
    'note:   trigger 1 of 1:': 'chosen_trigger_exact',
    'note: Verus printed one or more automatically chosen quantifier triggers': 'low_confidence_summary_exact',
}
HEX = re.compile(r'[0-9a-f]{64}')

def need(ok):
    if not ok:
        raise ValueError('invalid_note_reference_or_key')

def validate_reference(ref):
    need(type(ref) is dict and set(ref) == {
        'source_receipt','receipt_sha256','historical_raw_sha256','verifier_sha256',
        'source_sha256','canonicalizer','rows','for_acceptance'})
    need(ref['source_receipt'] == 'verification/wasm_store_windows_evidence.json'
         and ref['for_acceptance'] is False and all(
             type(ref[k]) is str and HEX.fullmatch(ref[k])
             for k in ('receipt_sha256','historical_raw_sha256','verifier_sha256','source_sha256')))
    rows = ref['rows']
    need(type(rows) is list and len(rows) == 5)
    expected = [
        ('automatic_trigger_exact',2688,5),
        ('chosen_trigger_exact',2689,17),
        ('automatic_trigger_exact',2778,5),
        ('chosen_trigger_exact',2779,17),
        ('low_confidence_summary_exact',2778,5),
    ]
    for i,(row,want) in enumerate(zip(rows,expected),1):
        need(type(row) is dict and set(row) == {
            'id','kind','source','line','column','canonical_sha256','canonical_bytes'})
        need(type(row['id']) is int and row['id'] == i and row['source'] == 'wasm_semantics.rs'
             and type(row['line']) is int and type(row['column']) is int
             and (row['kind'],row['line'],row['column']) == want
             and type(row['canonical_sha256']) is str and HEX.fullmatch(row['canonical_sha256'])
             and type(row['canonical_bytes']) is int and 0 < row['canonical_bytes'] <= MAX_NOTE)
    need(len({r['canonical_sha256'] for r in rows}) == len(rows))
    return rows

def canonical_key(block):
    # Exactly the unchanged strict gate's canonical key computation.
    c = TIMING.sub(r'\1 N seconds', block.strip())
    if c.startswith('note: function body check '):
        loc = TIMING_LOC.search(c)
        src = TIMING_SOURCE.search(c)
        need(loc is not None and src is not None and loc[1] == src[1]
             and len(re.findall(r'(?m)^\s*--> ',c)) == 1)
        lines = c.splitlines()
        need(all(TIMING_LINE.fullmatch(line) for line in lines[1:]))
        return (lines[0],loc[1],loc[2],src[2])
    return c

def head_category(head):
    if head in KIND:
        return KIND[head]
    if re.fullmatch(r'note: function body check (?:has been running for|finished in) \d+ seconds?',head):
        return 'timing_exact_head'
    if head == 'note: recommendation not met' or head.startswith('note: recommendation not met:'):
        return 'recommendation_head'
    if 'rlimit' in head.lower() or 'resource limit' in head.lower():
        return 'resource_limit_head'
    return 'other_note_head'

def observe(raw,mode,allowed,reference_rows):
    # Caller invokes this only after the original strict gate rejects.
    out = {'status':'not_verified_diagnostic_only','accepted_proof_results':0,
           'parse_state':'unavailable'}
    if type(raw) is not bytes:
        return {**out,'parse_state':'invalid_type'}
    out.update(bytes=len(raw),raw_sha256=hashlib.sha256(raw).hexdigest())
    if len(raw) > MAX_RAW:
        return {**out,'parse_state':'oversize_or_type'}
    try:
        t = raw.decode('utf-8','strict')
    except UnicodeError:
        return {**out,'parse_state':'non_utf8'}
    # These are independently recorded BOOLEAN components of the original
    # early rejection regex, not a new acceptance test.
    flags = {
        'warning_prefix':bool(re.search(r'(?mi)^\s*warning:',t)),
        'recommendation_colon_prefix':bool(re.search(r'(?mi)^\s*note: recommendation not met:',t)),
        'rlimit_anywhere':bool(re.search(r'(?mi)rlimit',t)),
        'original_combined_match':bool(re.search(r'(?mi)^\s*(warning:|note: recommendation not met:)|rlimit',t)),
    }
    out['original_regex']=flags
    rows = SUMMARY.findall(t)
    if mode not in ('positive','negative') or len(rows) != 1:
        return {**out,'parse_state':'unaligned_summary'}
    v,e = (int(x) for x in rows[0])
    trailer = f'verification results:: {v} verified, {e} errors'
    if mode == 'negative':
        trailer += f'\nerror: aborting due to {e} previous errors'
    if not t.rstrip().endswith(trailer):
        return {**out,'parse_state':'unaligned_footer'}
    body = t.rstrip()[:-len(trailer)].strip()
    blocks = re.split(r'(?m)(?=^(?:note:|error:|warning:))',body) if body else []
    notes = [b for b in blocks if b.strip() and b.splitlines()[0].startswith('note:')]
    out['note_blocks'] = len(notes)
    if len(notes) > MAX_NOTES or any(len(b.encode('utf-8')) > MAX_NOTE for b in notes):
        return {**out,'parse_state':'note_cap'}
    heads = collections.Counter()
    keys = collections.Counter()
    matches = collections.Counter()
    provenance = malformed = unmatched = 0
    for block in notes:
        head = block.splitlines()[0]
        heads[head_category(head)] += 1
        locs = LOCATION.findall(block)
        valid_location = None
        if len(locs) == 1:
            path,line,col = locs[0]
            line,col = int(line),int(col)
            loc = allowed.get(path)
            if loc is not None:
                source,columns = loc
                if 1 <= line <= len(columns) and 1 <= col <= columns[line-1]+1:
                    valid_location = (source,line,col)
                    provenance += 1
        try:
            key = canonical_key(block)
        except (ValueError,TypeError,KeyError):
            malformed += 1
            continue
        keys[key] += 1
        # Only non-timing exact historical whole-block keys can match
        # the reference. Never export unknown text or per-key unknown hashes.
        matched = False
        if type(key) is str:
            b = key.encode('utf-8')
            h = hashlib.sha256(b).hexdigest()
            for row in reference_rows:
                if (valid_location == ('verification/'+row['source'],row['line'],row['column'])
                    and head_category(head) == row['kind']
                    and len(b) == row['canonical_bytes'] and h == row['canonical_sha256']):
                    matches[row['id']] += 1
                    matched = True
                    break
        if not matched:
            unmatched += 1
    return {**out,'parse_state':'parsed_diagnostic_only',
            'header_categories':dict(sorted(heads.items())),
            'exact_canonicalizable_blocks':sum(keys.values()),
            'distinct_canonical_keys':len(keys),
            'duplicate_key_occurrences':sum(n-1 for n in keys.values()),
            'canonicalization_unavailable':malformed,
            'pinned_primary_location_count':provenance,
            'unlocated_or_ambiguous_count':len(notes)-provenance,
            'unmatched_canonical_blocks':unmatched,
            'reference_matches':[{'id':r['id'],'count':matches[r['id']]} for r in reference_rows],
            'reference_set_complete':all(matches[r['id']]==1 for r in reference_rows),
            'all_notes_exact_reference_once':len(notes)==len(reference_rows) and malformed==unmatched==0
                and all(matches[r['id']]==1 for r in reference_rows)}

def self_test():
    # Synthetic text only, never historical raw. A local reference row is
    # constructed for the one synthetic note to test the data path.
    b = b'note: automatically chose triggers for this expression:\n --> wasm_semantics.rs:2:3\n | sample\n'
    summary = b'verification results:: 188 verified, 0 errors\n'
    allowed = {'wasm_semantics.rs':('verification/wasm_semantics.rs',[20]*4)}
    r = [{'id':1,'kind':'automatic_trigger_exact','source':'wasm_semantics.rs',
          'line':2,'column':3,'canonical_sha256':hashlib.sha256(b.strip()).hexdigest(),
          'canonical_bytes':len(b.strip())}]
    n = 0
    def ck(raw,expected):
        nonlocal n
        v = observe(raw,'positive',allowed,r)
        assert v['accepted_proof_results']==0 and v['status']=='not_verified_diagnostic_only'
        assert all(v.get(k)==x for k,x in expected.items()),v
        assert 'sample' not in json.dumps(v) and 'unlisted' not in json.dumps(v)
        n += 1
    ck(b+summary,{'note_blocks':1,'duplicate_key_occurrences':0,'unmatched_canonical_blocks':0,
                  'reference_matches':[{'id':1,'count':1}],'all_notes_exact_reference_once':True})
    ck(b+b+summary,{'note_blocks':2,'distinct_canonical_keys':1,'duplicate_key_occurrences':1,
                    'reference_matches':[{'id':1,'count':2}],'all_notes_exact_reference_once':False})
    ck(b.replace(b'sample',b'unlisted')+summary,{'unmatched_canonical_blocks':1,
                                                'reference_matches':[{'id':1,'count':0}]})
    ck(b.replace(b'wasm_semantics.rs:2:3',b'other.rs:2:3')+summary,
       {'unlocated_or_ambiguous_count':1,'reference_matches':[{'id':1,'count':0}]})
    ck(b.replace(b'wasm_semantics.rs:2:3',b'wasm_semantics.rs:5:3')+summary,
       {'unlocated_or_ambiguous_count':1})
    ck(b.replace(b'automatically chose triggers for this expression:',b'  trigger 1 of 1:')+summary,
       {'header_categories':{'chosen_trigger_exact':1},'unmatched_canonical_blocks':1})
    ck(b'note: recommendation not met\n'+summary,
       {'header_categories':{'recommendation_head':1},
        'original_regex':{'warning_prefix':False,'recommendation_colon_prefix':False,
                          'rlimit_anywhere':False,'original_combined_match':False}})
    ck(b'note: recommendation not met: x\n'+summary,
       {'original_regex':{'warning_prefix':False,'recommendation_colon_prefix':True,
                          'rlimit_anywhere':False,'original_combined_match':True}})
    ck(b'warning: x\n'+summary,
       {'original_regex':{'warning_prefix':True,'recommendation_colon_prefix':False,
                          'rlimit_anywhere':False,'original_combined_match':True}})
    ck(b.replace(b'sample',b'rlimit')+summary,
       {'original_regex':{'warning_prefix':False,'recommendation_colon_prefix':False,
                          'rlimit_anywhere':True,'original_combined_match':True}})
    ck(b+summary+summary,{'parse_state':'unaligned_summary'})
    ck(b+summary+b'unlisted\n',{'parse_state':'unaligned_footer'})
    ck(b'\xff'+summary,{'parse_state':'non_utf8'})
    ck(b'x'*(MAX_RAW+1),{'parse_state':'oversize_or_type'})
    ck(b*(MAX_NOTES+1)+summary,{'parse_state':'note_cap'})
    ck(b+b'x'*MAX_NOTE+b'\n'+summary,{'parse_state':'note_cap'})
    ck(b'note: function body check finished in 5 seconds\n'+summary,
       {'canonicalization_unavailable':1,'exact_canonicalizable_blocks':0})
    ck(summary,{'note_blocks':0,'distinct_canonical_keys':0,'all_notes_exact_reference_once':False})
    return {'note_telemetry_controls':n,'accepted_proof_results':0}
